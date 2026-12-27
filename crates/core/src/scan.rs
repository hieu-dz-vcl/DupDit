//! Background scan orchestration with pause, resume, stop, and event delivery.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::cache::{Cache, CacheInput, CachedFile};
use crate::config::ScanConfig;
use crate::decode::{MemoryBudget, decode_file};
use crate::exact::find_exact_groups_with_control;
use crate::group_store::GroupStore;
use crate::hash::{dhash64, dhash256};
use crate::platform::Platform;
use crate::types::{FileId, FileInfo, Progress, ScanEvent, Summary};
use crate::validation::validate_config;
use crate::walk::walk_roots_with_control;

const EVENT_BUFFER_SIZE: usize = 256;
/// GroupStore can rebuild its canonical snapshot for relevant candidates. Batch
/// arrivals so that rebuild and UI diff costs are amortized across many files.
const GROUP_INGEST_BATCH_SIZE: usize = 32;

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("scan configuration is invalid: {0}")]
    InvalidConfig(String),
    #[error("failed to open cache: {0}")]
    Cache(#[from] crate::cache::CacheError),
}

struct ScanControl {
    paused: AtomicBool,
    stopped: AtomicBool,
    pause_state: Mutex<bool>,
    pause_changed: Condvar,
}

impl ScanControl {
    fn new() -> Self {
        Self {
            paused: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            pause_state: Mutex::new(false),
            pause_changed: Condvar::new(),
        }
    }

    fn pause(&self) {
        *self.pause_state.lock().expect("pause mutex") = true;
        self.paused.store(true, Ordering::Release);
    }

    fn resume(&self) {
        *self.pause_state.lock().expect("pause mutex") = false;
        self.paused.store(false, Ordering::Release);
        self.pause_changed.notify_all();
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.resume();
    }

    fn wait_if_paused(&self) {
        if !self.paused.load(Ordering::Acquire) {
            return;
        }
        let mut paused = self.pause_state.lock().expect("pause mutex");
        while *paused && !self.stopped.load(Ordering::Acquire) {
            paused = self.pause_changed.wait(paused).expect("pause condvar");
        }
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}

/// Handle for controlling a running scan and receiving its events.
pub struct ScanHandle {
    pub events: mpsc::Receiver<ScanEvent>,
    control: Arc<ScanControl>,
    join: Option<JoinHandle<()>>,
}

impl ScanHandle {
    pub fn pause(&self) {
        self.control.pause();
    }

    pub fn resume(&self) {
        self.control.resume();
    }

    pub fn stop(&self) {
        self.control.stop();
    }

    pub fn is_paused(&self) -> bool {
        self.control.paused.load(Ordering::Acquire)
    }

    pub fn join(mut self) -> Summary {
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let mut summary = Summary::default();
        for event in self.events.try_iter() {
            if let ScanEvent::Finished(final_summary) = event {
                summary = final_summary;
            }
        }
        summary
    }
}

pub struct Scanner;

impl Scanner {
    /// Starts a read-only background scan and returns immediately.
    pub fn start(config: ScanConfig, platform: Arc<dyn Platform>) -> Result<ScanHandle, ScanError> {
        if let Err(issues) = validate_config(&config) {
            let message = issues
                .iter()
                .map(|issue| format!("{}: {}", issue.field, issue.message))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(ScanError::InvalidConfig(message));
        }

        let (sender, events) = mpsc::sync_channel(EVENT_BUFFER_SIZE);
        let control = Arc::new(ScanControl::new());
        let worker_control = Arc::clone(&control);
        let join = thread::spawn(move || {
            run_scan(config, platform.as_ref(), &sender, worker_control.as_ref());
        });

        Ok(ScanHandle {
            events,
            control,
            join: Some(join),
        })
    }
}

fn send_event(sender: &mpsc::SyncSender<ScanEvent>, event: ScanEvent) -> bool {
    sender.send(event).is_ok()
}

fn run_scan(
    config: ScanConfig,
    platform: &dyn Platform,
    sender: &mpsc::SyncSender<ScanEvent>,
    control: &ScanControl,
) {
    let started = Instant::now();
    let walk_started = Instant::now();
    let walked = walk_roots_with_control(&config, platform, || {
        control.wait_if_paused();
        !control.is_stopped()
    });
    let _ = walk_started;

    // A stop requested during traversal must not proceed into hashing/decoding.
    if walked.cancelled || control.is_stopped() {
        let summary = Summary {
            walked: walked.files.len() as u64,
            hashed: 0,
            skipped: walked.skipped.len() as u64,
            groups: 0,
            reclaimable_bytes: 0,
            elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
        };
        let _ = send_event(sender, ScanEvent::Finished(summary));
        return;
    }

    let mut cache = config
        .cache_path
        .as_ref()
        .and_then(|path| Cache::open(path).ok());
    let exact = find_exact_groups_with_control(&walked.files, || {
        control.wait_if_paused();
        !control.is_stopped()
    });
    if exact.cancelled || control.is_stopped() {
        let summary = Summary {
            walked: walked.files.len() as u64,
            hashed: 0,
            skipped: walked.skipped.len() as u64,
            groups: 0,
            reclaimable_bytes: 0,
            elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
        };
        let _ = send_event(sender, ScanEvent::Finished(summary));
        return;
    }
    let mut exact_hashes = std::collections::HashMap::new();
    for group in &exact.groups {
        for member in &group.members {
            exact_hashes.insert(member.path.clone(), group.hash);
        }
    }

    let mut skipped = walked.skipped.len() + exact.skipped.len();
    for item in walked.skipped.iter().chain(exact.skipped.iter()) {
        if !send_event(sender, ScanEvent::Skipped(item.clone())) {
            return;
        }
    }

    let budget = MemoryBudget::new(config.mem_budget_bytes);
    let mut store = GroupStore::new(config.clone());
    let mut batch_inputs = Vec::new();
    let mut pending_groups = Vec::with_capacity(GROUP_INGEST_BATCH_SIZE);
    let mut hashed = 0u64;

    for (index, file) in walked.files.iter().enumerate() {
        control.wait_if_paused();
        if control.is_stopped() {
            break;
        }

        let id = FileId(index as u64 + 1);
        let cached = cache
            .as_mut()
            .and_then(|cache| cache.get(&file.path, file.size, file.mtime).ok())
            .flatten()
            .map(|mut cached| {
                cached.info.id = id;
                cached
            })
            .or_else(|| match decode_file(&file.path, &budget) {
                Ok(decoded) => {
                    // Decoding is currently synchronous; honor Stop immediately when
                    // the active image finishes, before hashing or storing its result.
                    control.wait_if_paused();
                    if control.is_stopped() {
                        return None;
                    }
                    if decoded.width.min(decoded.height) < config.min_short_side {
                        skipped += 1;
                        let item = crate::types::SkippedFile {
                            path: file.path.clone(),
                            reason: format!(
                                "short side below minimum ({} px)",
                                config.min_short_side
                            ),
                        };
                        let _ = send_event(sender, ScanEvent::Skipped(item));
                        return None;
                    }
                    let dhash64 = dhash64(&decoded.gray256);
                    let dhash256 = dhash256(&decoded.gray256);
                    let full_hash = exact_hashes.get(&file.path).copied();
                    let cached = CachedFile {
                        info: FileInfo {
                            id,
                            path: file.path.clone(),
                            size: file.size,
                            mtime: file.mtime,
                            width: decoded.width,
                            height: decoded.height,
                            has_exif: decoded.has_exif,
                            ext: file.ext.clone(),
                        },
                        dhash64,
                        dhash256,
                        gray256: decoded.gray256,
                        chroma: decoded.chroma,
                        full_hash,
                    };
                    if let Some(cache) = cache.as_mut() {
                        let mut input = CacheInput::new(
                            cached.info.path.clone(),
                            cached.info.size,
                            cached.info.mtime,
                            cached.info.ext.clone(),
                            crate::decode::Decoded {
                                width: cached.info.width,
                                height: cached.info.height,
                                orientation: decoded.orientation,
                                has_exif: cached.info.has_exif,
                                gray256: cached.gray256.clone(),
                                chroma: cached.chroma.clone(),
                            },
                        );
                        if let Some(full_hash) = cached.full_hash {
                            input = input.with_full_hash(full_hash);
                        }
                        batch_inputs.push(input);
                        if batch_inputs.len() >= 50 {
                            let _ = cache.store_batched(&batch_inputs);
                            batch_inputs.clear();
                        }
                    }
                    Some(cached)
                }
                Err(error) => {
                    skipped += 1;
                    let item = crate::types::SkippedFile {
                        path: file.path.clone(),
                        reason: format!("decode error: {error}"),
                    };
                    let _ = send_event(sender, ScanEvent::Skipped(item));
                    None
                }
            });

        if control.is_stopped() {
            break;
        }

        if let Some(cached) = cached {
            hashed += 1;
            pending_groups.push(cached);
            if pending_groups.len() >= GROUP_INGEST_BATCH_SIZE
                && !flush_group_batch(&mut store, &mut pending_groups, sender)
            {
                return;
            }
        }

        let progress = Progress {
            walked: walked.files.len().min(index + 1) as u64,
            hashed,
            skipped: skipped as u64,
            groups: store.groups().len() as u64,
            reclaimable_bytes: store.reclaimable_bytes(),
            eta_seconds: None,
        };
        if !send_event(sender, ScanEvent::Progress(progress)) {
            return;
        }
    }

    if !flush_group_batch(&mut store, &mut pending_groups, sender) {
        return;
    }

    if !batch_inputs.is_empty()
        && let Some(cache) = cache.as_mut()
    {
        let _ = cache.store_batched(&batch_inputs);
    }

    let summary = Summary {
        walked: walked.files.len() as u64,
        hashed,
        skipped: skipped as u64,
        groups: store.groups().len() as u64,
        reclaimable_bytes: store.reclaimable_bytes(),
        elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
    };
    let _ = send_event(sender, ScanEvent::Finished(summary));
}

/// Applies a bounded batch to the single-owner GroupStore. The batch size
/// amortizes canonical regrouping and event-diff work while bounding retained
/// grayscale buffers to a small, predictable number.
fn flush_group_batch(
    store: &mut GroupStore,
    pending: &mut Vec<crate::cache::CachedFile>,
    sender: &mpsc::SyncSender<ScanEvent>,
) -> bool {
    if pending.is_empty() {
        return true;
    }

    let before = store.groups().to_vec();
    store.upsert_many(std::mem::take(pending));
    emit_group_changes(sender, &before, store.groups())
}

fn emit_group_changes(
    sender: &mpsc::SyncSender<ScanEvent>,
    before: &[crate::types::Group],
    after: &[crate::types::Group],
) -> bool {
    use std::collections::{HashMap, HashSet};

    let before_by_id: HashMap<_, _> = before.iter().map(|group| (group.id, group)).collect();
    let after_ids: HashSet<_> = after.iter().map(|group| group.id).collect();

    for group in after {
        if let Some(previous) = before_by_id.get(&group.id) {
            if *previous != group
                && !send_event(
                    sender,
                    ScanEvent::GroupChanged {
                        id: group.id,
                        group: group.clone(),
                    },
                )
            {
                return false;
            }
        } else if !send_event(sender, ScanEvent::GroupAdded(group.clone())) {
            return false;
        }
    }
    for group in before {
        if !after_ids.contains(&group.id) && !send_event(sender, ScanEvent::GroupRemoved(group.id))
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::default_platform;
    use image::{DynamicImage, ImageBuffer, Rgb};
    use std::time::Duration;
    use tempfile::tempdir;

    fn write_png(path: &std::path::Path) {
        let pixels: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(320, 240, |x, y| {
            Rgb([(x * 3) as u8, (y * 5) as u8, ((x + y) * 7) as u8])
        });
        DynamicImage::ImageRgb8(pixels).save(path).unwrap();
    }

    #[test]
    fn batched_group_update_emits_changed_snapshot_when_reference_improves() {
        use crate::types::FileInfo;
        use std::path::PathBuf;
        use std::time::{Duration, UNIX_EPOCH};

        fn cached(id: u64, hash: u64, width: u32) -> CachedFile {
            CachedFile {
                info: FileInfo {
                    id: FileId(id),
                    path: PathBuf::from(format!("{id}.png")),
                    size: 10_000 + id,
                    mtime: UNIX_EPOCH + Duration::from_secs(id),
                    width,
                    height: width,
                    has_exif: false,
                    ext: "png".into(),
                },
                dhash64: hash,
                dhash256: [0; 32],
                gray256: Box::new([100; 256 * 256]),
                chroma: None,
                full_hash: None,
            }
        }

        let mut config = ScanConfig::new(vec![]);
        config.max_dist = 1;
        let mut store = GroupStore::new(config);
        store.upsert_many([cached(1, 0, 1_000), cached(2, 1, 800)]);
        assert_eq!(store.groups().len(), 1);
        let before = store.groups().to_vec();

        // A higher-quality reference matches file 1 but not file 2. The
        // canonical rebuild must split the old group and publish its new state.
        store.upsert_many([cached(3, 2, 1_200)]);
        let (sender, receiver) = mpsc::sync_channel(8);
        assert!(emit_group_changes(&sender, &before, store.groups()));

        let events = receiver.try_iter().collect::<Vec<_>>();
        assert_eq!(events.len(), 1);
        assert!(matches!(
            &events[0],
            ScanEvent::GroupChanged { id, group }
                if *id == group.id && group.members[0].file == FileId(3)
                    && group.members.iter().map(|member| member.file).collect::<Vec<_>>()
                        == vec![FileId(3), FileId(1)]
        ));
    }

    #[test]
    fn scanner_emits_finished_for_a_real_png_directory() {
        let dir = tempdir().unwrap();
        write_png(&dir.path().join("anh-a.png"));
        write_png(&dir.path().join("anh-b.png"));

        let mut config = ScanConfig::new(vec![dir.path().to_path_buf()]);
        config.min_bytes = 1;
        let handle = Scanner::start(config, default_platform()).expect("scanner should start");

        let mut saw_finished = false;
        for event in handle.events.iter() {
            if matches!(event, ScanEvent::Finished(_)) {
                saw_finished = true;
                break;
            }
        }
        assert!(saw_finished);
    }

    #[test]
    fn scanner_pause_resume_and_stop_controls_remain_responsive() {
        let dir = tempdir().unwrap();
        for index in 0..8 {
            write_png(&dir.path().join(format!("anh-{index}.png")));
        }
        let mut config = ScanConfig::new(vec![dir.path().to_path_buf()]);
        config.min_bytes = 1;
        let handle = Scanner::start(config, default_platform()).expect("scanner should start");

        handle.pause();
        assert!(handle.is_paused());
        thread::sleep(Duration::from_millis(20));
        handle.resume();
        assert!(!handle.is_paused());

        handle.stop();
        let mut saw_finished = false;
        while let Ok(event) = handle.events.recv_timeout(Duration::from_secs(2)) {
            if matches!(event, ScanEvent::Finished(_)) {
                saw_finished = true;
                break;
            }
        }
        assert!(saw_finished);
    }
}
