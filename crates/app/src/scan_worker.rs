//! Background worker for the first safe GUI scan mode.
//!
//! This phase reports byte-identical files only. Perceptual matching is kept in
//! the core/CLI pipeline until the UI can consume bounded-memory scan events.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use dupdit_core::config::ScanConfig;
use dupdit_core::decode::{MemoryBudget, decode_file};
use dupdit_core::exact::find_exact_groups;
use dupdit_core::platform::default_platform;
use dupdit_core::types::append_skipped_log;
use dupdit_core::validation::validate_config;
use dupdit_core::walk::walk_roots;

#[derive(Debug, Clone)]
pub struct ImageRow {
    pub path: PathBuf,
    pub size: u64,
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
    },
    Failed(String),
}

pub fn start_scan(roots: Vec<PathBuf>) -> Receiver<ScanMessage> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || run_scan(roots, sender));
    receiver
}

fn run_scan(roots: Vec<PathBuf>, sender: Sender<ScanMessage>) {
    let started = Instant::now();
    let config = ScanConfig::new(roots);
    if let Err(issues) = validate_config(&config) {
        let message = issues
            .iter()
            .map(|issue| format!("{}: {}", issue.field, issue.message))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = sender.send(ScanMessage::Failed(message));
        return;
    }
    let platform = default_platform();

    if sender
        .send(ScanMessage::Status("Đang duyệt thư mục…".to_owned()))
        .is_err()
    {
        return;
    }

    let walked = walk_roots(&config, platform.as_ref());
    let scanned = walked.files.len();
    let mut skipped = walked.skipped;

    if sender
        .send(ScanMessage::Status(format!(
            "Đã tìm thấy {scanned} file ảnh. Đang kiểm tra bản trùng từng byte…"
        )))
        .is_err()
    {
        return;
    }

    let exact = find_exact_groups(&walked.files);
    skipped.extend(exact.skipped);
    let mut groups: Vec<DuplicateGroup> = exact
        .groups
        .iter()
        .map(|group| DuplicateGroup {
            images: group
                .members
                .iter()
                .map(|member| ImageRow {
                    path: member.path.clone(),
                    size: member.size,
                    thumbnail: None,
                })
                .collect(),
        })
        .collect();

    // Decode only confirmed duplicate members, not the entire library. Retained
    // previews are capped to keep UI memory bounded even for pathological sets.
    const MAX_PREVIEWS: usize = 4_096;
    let budget = MemoryBudget::new(128 * 1024 * 1024);
    let mut previews = 0usize;
    for group in &mut groups {
        for image in &mut group.images {
            if previews >= MAX_PREVIEWS {
                break;
            }
            if let Ok(decoded) = decode_file(&image.path, &budget) {
                image.thumbnail = Some(Box::new(downsample_gray64(&decoded.gray256)));
                previews += 1;
            }
        }
        if previews >= MAX_PREVIEWS {
            break;
        }
    }

    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
        && let Err(error) = append_skipped_log(&directory.join("skipped.txt"), &skipped)
    {
        let _ = sender.send(ScanMessage::Status(format!(
            "Không ghi được skipped.txt: {error}"
        )));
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
        .sum();

    if sender.send(ScanMessage::Groups(groups.clone())).is_err() {
        return;
    }

    let _ = sender.send(ScanMessage::Finished {
        scanned,
        groups: groups.len(),
        duplicate_files,
        reclaimable_bytes,
        skipped: skipped.len(),
        elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
    });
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
    fn background_worker_reports_byte_identical_groups_and_summary() {
        let root = temp_dir();
        let bytes = vec![0x5Au8; 16 * 1024];
        std::fs::write(root.join("one.jpg"), &bytes).unwrap();
        std::fs::write(root.join("copy.jpg"), &bytes).unwrap();
        std::fs::write(root.join("different.jpg"), vec![0xA5u8; 16 * 1024]).unwrap();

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
