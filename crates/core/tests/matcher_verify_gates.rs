use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use dupdit_core::cache::CachedFile;
use dupdit_core::config::ScanConfig;
use dupdit_core::matcher::verify_near;
use dupdit_core::types::{FileId, FileInfo};

fn cached_file(id: u64) -> CachedFile {
    CachedFile {
        info: FileInfo {
            id: FileId(id),
            path: PathBuf::from(format!("{id}.png")),
            size: 12_000,
            mtime: UNIX_EPOCH + Duration::from_secs(id),
            width: 200,
            height: 100,
            has_exif: false,
            ext: "png".into(),
        },
        dhash64: 0,
        dhash256: [0; 32],
        gray256: Box::new([100; 256 * 256]),
        full_hash: None,
    }
}

#[test]
fn verify_near_rejects_aspect_ratio_outside_tolerance() {
    let reference = cached_file(1);
    let mut candidate = cached_file(2);
    candidate.info.width = 210;

    assert!(!verify_near(
        &reference,
        &candidate,
        &ScanConfig::new(vec![])
    ));
}

#[test]
fn verify_near_rejects_256_bit_hash_beyond_configured_limit() {
    let reference = cached_file(1);
    let mut candidate = cached_file(2);
    // 6 bytes set means 48 differing bits; the default limit is 4 * 10 = 40.
    candidate.dhash256[..6].fill(0xff);

    assert!(!verify_near(
        &reference,
        &candidate,
        &ScanConfig::new(vec![])
    ));
}

#[test]
fn verify_near_rejects_a_block_whose_mean_difference_exceeds_limit() {
    let reference = cached_file(1);
    let mut candidate = cached_file(2);
    // Change one complete 4x4 block by 9 grayscale levels.
    candidate.gray256[..4].fill(109);
    candidate.gray256[256..260].fill(109);
    candidate.gray256[512..516].fill(109);
    candidate.gray256[768..772].fill(109);

    assert!(!verify_near(
        &reference,
        &candidate,
        &ScanConfig::new(vec![])
    ));
}

#[test]
fn verify_near_accepts_files_that_pass_all_three_gates() {
    let reference = cached_file(1);
    let candidate = cached_file(2);

    assert!(verify_near(
        &reference,
        &candidate,
        &ScanConfig::new(vec![])
    ));
}
