use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use dupdit_core::cache::CachedFile;
use dupdit_core::config::ScanConfig;
use dupdit_core::matcher::verify_near;
use dupdit_core::types::{FileId, FileInfo};

fn cached_file(id: u64, width: u32, height: u32, gray_value: u8) -> CachedFile {
    CachedFile {
        info: FileInfo {
            id: FileId(id),
            path: PathBuf::from(format!("fixture-{id}.png")),
            size: 12_000 + id,
            mtime: UNIX_EPOCH + Duration::from_secs(id),
            width,
            height,
            has_exif: false,
            ext: "png".to_owned(),
        },
        dhash64: 0,
        dhash256: [0; 32],
        gray256: Box::new([gray_value; 256 * 256]),
        chroma: None,
        full_hash: None,
    }
}

fn strict_config() -> ScanConfig {
    let mut config = ScanConfig::new(Vec::new());
    config.max_dist = 0;
    config.dist256_mult = 1;
    config.ratio_tol = 0.02;
    config.block_mean_max = 16.0;
    config
}

#[test]
fn verify_accepts_files_when_all_three_gates_pass() {
    let reference = cached_file(1, 2000, 1500, 100);
    let candidate = cached_file(2, 1200, 900, 100);

    assert!(verify_near(&reference, &candidate, &strict_config()));
}

#[test]
fn verify_rejects_candidate_when_aspect_ratio_gate_fails() {
    let reference = cached_file(1, 2000, 1500, 100);
    let mut candidate = cached_file(2, 2050, 1500, 100);
    candidate.dhash256 = reference.dhash256;

    assert!(!verify_near(&reference, &candidate, &strict_config()));
}

#[test]
fn verify_rejects_candidate_when_dhash256_gate_fails() {
    let reference = cached_file(1, 2000, 1500, 100);
    let mut candidate = cached_file(2, 2000, 1500, 100);
    candidate.dhash256[0] = 1;

    assert!(!verify_near(&reference, &candidate, &strict_config()));
}

#[test]
fn verify_rejects_candidate_when_local_content_differs() {
    let mut reference = cached_file(1, 2000, 1500, 100);
    let mut candidate = cached_file(2, 2000, 1500, 100);
    // Same image except one 64x64 region (a pasted logo / edited area).
    for y in 0..256 {
        for x in 0..256 {
            reference.gray256[y * 256 + x] = (x as u8) / 2;
            candidate.gray256[y * 256 + x] = if x < 64 && y < 64 { 255 } else { (x as u8) / 2 };
        }
    }

    assert!(!verify_near(&reference, &candidate, &strict_config()));
}

#[test]
fn verify_accepts_global_brightness_and_contrast_change() {
    let mut reference = cached_file(1, 2000, 1500, 100);
    let mut candidate = cached_file(2, 2000, 1500, 100);
    for y in 0..256 {
        for x in 0..256 {
            let base = ((x * 3 + y) % 200) as f64 + 20.0;
            reference.gray256[y * 256 + x] = base as u8;
            candidate.gray256[y * 256 + x] = (base * 0.8 + 25.0) as u8;
        }
    }

    assert!(verify_near(&reference, &candidate, &strict_config()));
}
