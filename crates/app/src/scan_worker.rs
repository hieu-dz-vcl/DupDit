//! Background worker for the first safe GUI scan mode.
//!
//! This phase reports byte-identical files only. Perceptual matching is kept in
//! the core/CLI pipeline until the UI can consume bounded-memory scan events.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use dupdit_core::config::ScanConfig;
use dupdit_core::exact::find_exact_groups;
use dupdit_core::platform::default_platform;
use dupdit_core::walk::walk_roots;

#[derive(Debug, Clone)]
pub struct ImageRow {
    pub path: PathBuf,
    pub size: u64,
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

    let groups: Vec<DuplicateGroup> = exact
        .groups
        .iter()
        .map(|group| DuplicateGroup {
            images: group
                .members
                .iter()
                .map(|member| ImageRow {
                    path: member.path.clone(),
                    size: member.size,
                })
                .collect(),
        })
        .collect();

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
