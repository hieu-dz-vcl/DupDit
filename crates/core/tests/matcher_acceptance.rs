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
        phash64: 0,
        dhash256: [0; 32],
        gray256: Box::new([gray_value; 256 * 256]),
        full_hash: None,
    }
}

fn strict_config() -> ScanConfig {
    let mut config = ScanConfig::new(Vec::new());
    config.max_dist = 0;
    config.dist256_mult = 1;
    config.ratio_tol = 0.02;
    config.block_max = 8.5;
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
fn verify_rejects_candidate_when_largest_block_difference_exceeds_limit() {
    let reference = cached_file(1, 2000, 1500, 100);
    let candidate = cached_file(2, 2000, 1500, 109);

    assert!(!verify_near(&reference, &candidate, &strict_config()));
}

#[test]
fn sparse_drawing_with_shared_title_block_but_different_content_is_rejected() {
    let mut reference = cached_file(1, 2000, 1500, 255);
    let mut candidate = cached_file(2, 2000, 1500, 255);

    // Shared title-block stroke near the bottom-right corner.
    for x in 208..248 {
        reference.gray256[224 * 256 + x] = 0;
        candidate.gray256[224 * 256 + x] = 0;
    }
    // Different sparse drawing content: one thin line moved by ten pixels.
    for x in 24..180 {
        reference.gray256[48 * 256 + x] = 0;
        candidate.gray256[58 * 256 + x] = 0;
    }

    // Hold the dHash256 channel equal so this case specifically exercises
    // the local-block safeguard against sparse drawing false positives.
    candidate.dhash256 = reference.dhash256;
    assert!(!verify_near(&reference, &candidate, &strict_config()));
}

#[test]
fn verify_accepts_block_difference_at_the_configured_boundary() {
    let reference = cached_file(1, 2000, 1500, 100);
    let mut candidate = cached_file(2, 2000, 1500, 108);
    for y in 0..256 {
        for x in 0..256 {
            if (x + y) % 2 == 1 {
                candidate.gray256[y * 256 + x] = 109;
            }
        }
    }

    // Every 4×4 block contains eight pixels at +8 and eight at +9: mean 8.5.
    assert!(verify_near(&reference, &candidate, &strict_config()));
}
