//! Background worker for read-only near-duplicate image scanning.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Instant, SystemTime};

use dupdit_core::config::ScanConfig;
use dupdit_core::decode::{MemoryBudget, decode_file};
use dupdit_core::platform::default_platform;
use dupdit_core::types::append_skipped_log;
use dupdit_core::validation::validate_config;
use dupdit_core::version_match::{
    ImageRecord, MatchPhase, VersionGroup, find_version_groups_with_control,
};
use dupdit_core::walk::{WalkedFile, walk_roots_with_control};

#[derive(Debug, Clone)]
pub struct ImageRow {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: Option<SystemTime>,
    /// Bounded 64×64 grayscale preview; absent when decoding fails or the cap is reached.
    pub thumbnail: Option<Box<[u8; 64 * 64]>>,
}

#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub images: Vec<ImageRow>,
}

#[derive(Debug)]
pub enum ScanMessage {
    Status(String),
    Groups(Vec<DuplicateGroup>),
    Finished {
        scanned: usize,
        groups: usize,
        duplicate_files: usize,
        reclaimable_bytes: u64,
        skipped: usize,
        elapsed_ms: u64,
        /// Problem that must stay visible after the scan; a `Status` would be
        /// overwritten by the completion text in the same frame.
        warning: Option<String>,
    },
    Cancelled,
    Failed(String),
}

#[cfg(test)]
pub fn start_scan(roots: Vec<PathBuf>) -> Receiver<ScanMessage> {
    start_scan_cancellable(roots).0
}

pub fn start_scan_cancellable(roots: Vec<PathBuf>) -> (Receiver<ScanMessage>, Arc<AtomicBool>) {
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || run_scan(roots, sender, worker_cancel));
    (receiver, cancel)
}

fn is_cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

fn send_cancelled(sender: &Sender<ScanMessage>) {
    let _ = sender.send(ScanMessage::Cancelled);
}

/// Cache database next to the executable, like `skipped.txt`.
fn cache_db_path() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("cache.db"))
}

/// Status line for a matching-progress event, or `None` when the event is too
/// frequent to forward (every 16th item and the last one are sent).
fn progress_status(phase: MatchPhase, done: usize, total: usize) -> Option<String> {
    let label = match phase {
        MatchPhase::Clustering => {
            return (done == 0).then(|| "Đang gom các file giống hệt nhau…".to_owned());
        }
        MatchPhase::Hashing => "Đang giải mã và băm ảnh",
        MatchPhase::Verifying => "Đang xác minh các phiên bản",
    };
    (done.is_multiple_of(16) || done == total).then(|| format!("{label} {done}/{total}…"))
}

fn run_scan(roots: Vec<PathBuf>, sender: Sender<ScanMessage>, cancel: Arc<AtomicBool>) {
    let started = Instant::now();
    if is_cancelled(&cancel) {
        send_cancelled(&sender);
        return;
    }

    let mut config = ScanConfig::new(roots);
    if let Err(issues) = validate_config(&config) {
        let message = issues
            .iter()
            .map(|issue| format!("{}: {}", issue.field, issue.message))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = sender.send(ScanMessage::Failed(message));
        return;
    }
    // The cache only speeds up rescans, so it is configured after validation and a
    // missing location is a warning, not a failure.
    config.cache_path = cache_db_path();
    if config.cache_path.is_none()
        && sender
            .send(ScanMessage::Status(
                "Không xác định được thư mục cache; quét không dùng cache.".to_owned(),
            ))
            .is_err()
    {
        return;
    }
    let platform = default_platform();

    if sender
        .send(ScanMessage::Status("Đang duyệt thư mục…".to_owned()))
        .is_err()
    {
        return;
    }

    let walked = walk_roots_with_control(&config, platform.as_ref(), || !is_cancelled(&cancel));
    if is_cancelled(&cancel) {
        send_cancelled(&sender);
        return;
    }

    let scanned = walked.files.len();
    let mut skipped = walked.skipped;

    if sender
        .send(ScanMessage::Status(format!(
            "Đã tìm thấy {scanned} file ảnh. Đang tìm các phiên bản cùng ảnh…"
        )))
        .is_err()
    {
        return;
    }

    let progress = |phase: MatchPhase, done: usize, total: usize| {
        if let Some(text) = progress_status(phase, done, total)
            && sender.send(ScanMessage::Status(text)).is_err()
        {
            // The receiver is gone: stop the pipeline instead of scanning for nobody.
            cancel.store(true, Ordering::Relaxed);
        }
    };
    let matched = match find_version_groups_with_control(&walked.files, &config, &cancel, &progress)
    {
        Ok(Some(outcome)) => outcome,
        Ok(None) => {
            send_cancelled(&sender);
            return;
        }
        Err(error) => {
            let _ = sender.send(ScanMessage::Failed(error.to_string()));
            return;
        }
    };
    if is_cancelled(&cancel) {
        send_cancelled(&sender);
        return;
    }

    skipped.extend(matched.skipped);
    let mut groups = build_rows(&matched.groups, &walked.files);

    // Retain previews only for matched group members. The cap keeps UI memory
    // bounded even when a large corpus contains many matching versions.
    const MAX_PREVIEWS: usize = 4_096;
    let total_members: usize = groups.iter().map(|group| group.images.len()).sum();
    let preview_target = total_members.min(MAX_PREVIEWS);
    if preview_target > 0
        && sender
            .send(ScanMessage::Status(format!(
                "Đang tạo ảnh xem trước 0/{preview_target}…"
            )))
            .is_err()
    {
        return;
    }

    let budget = MemoryBudget::new(128 * 1024 * 1024);
    // Counts every attempted preview, decoded or not, so progress reaches
    // `preview_target` even when some files fail to decode.
    let mut processed = 0usize;
    for group in &mut groups {
        for image in &mut group.images {
            if is_cancelled(&cancel) {
                send_cancelled(&sender);
                return;
            }
            if processed >= MAX_PREVIEWS {
                break;
            }
            if let Ok(decoded) = decode_file(&image.path, &budget) {
                image.thumbnail = Some(Box::new(downsample_gray64(&decoded.gray256)));
            }
            processed += 1;
            if (processed.is_multiple_of(16) || processed == preview_target)
                && sender
                    .send(ScanMessage::Status(format!(
                        "Đang tạo ảnh xem trước {processed}/{preview_target}…"
                    )))
                    .is_err()
            {
                cancel.store(true, Ordering::Relaxed);
                return;
            }
        }
        if processed >= MAX_PREVIEWS {
            break;
        }
    }

    if is_cancelled(&cancel) {
        send_cancelled(&sender);
        return;
    }

    let mut warning = None;
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
        && let Err(error) = append_skipped_log(&directory.join("skipped.txt"), &skipped)
    {
        warning = Some(format!("Không ghi được skipped.txt: {error}"));
    }

    let duplicate_files: usize = groups.iter().map(|group| group.images.len()).sum();
    let reclaimable_bytes: u64 = groups
        .iter()
        .map(|group| {
            group
                .images
                .iter()
                .skip(1)
                .fold(0_u64, |sum, image| sum.saturating_add(image.size))
        })
        .fold(0_u64, u64::saturating_add);
    let group_count = groups.len();
    if sender.send(ScanMessage::Groups(groups)).is_err() {
        return;
    }

    let _ = sender.send(ScanMessage::Finished {
        scanned,
        groups: group_count,
        duplicate_files,
        reclaimable_bytes,
        skipped: skipped.len(),
        elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
        warning,
    });
}

/// Turns matcher groups into UI rows, reference first.
///
/// `mtime` comes from the walk, not from the disk now: it is the snapshot file
/// actions verify against, so a file rewritten during the scan is rejected.
fn build_rows(groups: &[VersionGroup], walked: &[WalkedFile]) -> Vec<DuplicateGroup> {
    let mtimes: HashMap<&Path, SystemTime> = walked
        .iter()
        .map(|file| (file.path.as_path(), file.mtime))
        .collect();
    let row = |record: &ImageRecord| ImageRow {
        path: record.path.clone(),
        size: record.size,
        mtime: mtimes.get(record.path.as_path()).copied(),
        thumbnail: None,
    };
    groups
        .iter()
        .map(|group| DuplicateGroup {
            images: std::iter::once(&group.reference)
                .chain(group.members.iter().map(|member| &member.image))
                .map(row)
                .collect(),
        })
        .collect()
}

/// Reduces the normalized 256×256 grayscale buffer to a 64×64 nearest-neighbor preview.
fn downsample_gray64(source: &[u8; 256 * 256]) -> [u8; 64 * 64] {
    let mut output = [0u8; 64 * 64];
    for y in 0..64 {
        for x in 0..64 {
            output[y * 64 + x] = source[(y * 4) * 256 + (x * 4)];
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("dupdit-worker-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn background_worker_reports_same_image_versions_and_summary() {
        use image::{GrayImage, Luma};

        let root = temp_dir();
        let make_image = |salt: u32| {
            GrayImage::from_fn(640, 480, |x, y| {
                let value = x
                    .wrapping_mul(73)
                    .wrapping_add(y.wrapping_mul(151))
                    .wrapping_add(x.wrapping_mul(y).wrapping_mul(19))
                    .wrapping_add(salt);
                Luma([(value & 255) as u8])
            })
        };
        make_image(0).save(root.join("one.png")).unwrap();
        std::fs::copy(root.join("one.png"), root.join("copy.png")).unwrap();
        make_image(97).save(root.join("different.png")).unwrap();

        let receiver = start_scan(vec![root.clone()]);
        let messages = receiver.into_iter().collect::<Vec<_>>();

        let groups = messages
            .iter()
            .find_map(|message| match message {
                ScanMessage::Groups(groups) => Some(groups),
                _ => None,
            })
            .expect("worker should publish groups");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].images.len(), 2);
        // Without a walk snapshot every file action on the row would be refused.
        assert!(groups[0].images.iter().all(|image| image.mtime.is_some()));

        let summary = messages
            .iter()
            .find_map(|message| match message {
                ScanMessage::Finished {
                    scanned,
                    groups,
                    duplicate_files,
                    ..
                } => Some((*scanned, *groups, *duplicate_files)),
                _ => None,
            })
            .expect("worker should publish a summary");
        assert_eq!(summary, (3, 1, 2));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rows_keep_the_mtime_recorded_by_the_walk() {
        let root = temp_dir();
        let path = root.join("a.png");
        std::fs::write(&path, b"scanned").unwrap();
        let seen = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let walked = [WalkedFile {
            path: path.clone(),
            size: 7,
            mtime: seen,
            ext: "png".to_owned(),
        }];
        // Same size, rewritten after the walk: the snapshot must not absorb it.
        std::fs::write(&path, b"changed").unwrap();
        let groups = [VersionGroup {
            reference: ImageRecord {
                path,
                size: 7,
                width: 300,
                height: 300,
            },
            members: Vec::new(),
        }];

        let rows = build_rows(&groups, &walked);
        assert_eq!(rows[0].images[0].mtime, Some(seen));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_scan_stops_and_reports_cancelled() {
        let cancel = Arc::new(AtomicBool::new(true));
        let (sender, receiver) = mpsc::channel();
        run_scan(Vec::new(), sender, cancel);
        let messages = receiver.into_iter().collect::<Vec<_>>();
        assert!(
            messages
                .iter()
                .any(|message| matches!(message, ScanMessage::Cancelled))
        );
        assert!(!messages.iter().any(|message| matches!(
            message,
            ScanMessage::Groups(_) | ScanMessage::Finished { .. }
        )));
    }

    #[test]
    fn progress_status_forwards_every_sixteenth_item_and_the_last_one() {
        assert!(progress_status(MatchPhase::Hashing, 5, 100).is_none());
        assert!(progress_status(MatchPhase::Hashing, 16, 100).is_some());
        assert!(progress_status(MatchPhase::Verifying, 7, 7).is_some());
        let text = progress_status(MatchPhase::Hashing, 32, 100).unwrap();
        assert!(text.contains("32/100"), "{text}");
    }

    #[test]
    fn clustering_progress_is_announced_once_at_the_start() {
        assert!(progress_status(MatchPhase::Clustering, 0, 40).is_some());
        assert!(progress_status(MatchPhase::Clustering, 40, 40).is_none());
    }

    #[test]
    fn thumbnail_downsampling_keeps_expected_corner_samples() {
        let mut source = [0u8; 256 * 256];
        source[0] = 10;
        source[4 * 256 + 4] = 20;
        source[252 * 256 + 252] = 30;
        let thumb = downsample_gray64(&source);
        assert_eq!(thumb[0], 10);
        assert_eq!(thumb[65], 20);
        assert_eq!(thumb[63 * 64 + 63], 30);
    }

    #[test]
    fn empty_roots_are_reported_without_panicking() {
        let receiver = start_scan(Vec::new());
        let messages = receiver.into_iter().collect::<Vec<_>>();
        assert!(
            messages
                .iter()
                .any(|message| matches!(message, ScanMessage::Failed(_)))
        );
    }
}
