use dupdit_core::{
    cache::CachedFile,
    config::ScanConfig,
    matcher::{max_block_mean_difference, verify_near},
    types::{FileId, FileInfo},
};
use std::{
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

fn cached_file(id: u64) -> CachedFile {
    CachedFile {
        info: FileInfo {
            id: FileId(id),
            path: PathBuf::from(format!("{id}.png")),
            size: 1024,
            mtime: UNIX_EPOCH + Duration::from_secs(id),
            width: 200,
            height: 100,
            has_exif: false,
            ext: "png".into(),
        },
        dhash64: 0,
        dhash256: [0; 32],
        gray256: Box::new([127; 256 * 256]),
        chroma: None,
        full_hash: None,
    }
}

#[test]
fn accepts_pair_when_all_three_spec_gates_pass() {
    let a = cached_file(1);
    let b = cached_file(2);
    assert!(verify_near(&a, &b, &ScanConfig::new(vec![])));
}

#[test]
fn rejects_pair_when_aspect_ratio_gate_fails() {
    let a = cached_file(1);
    let mut b = cached_file(2);
    b.info.height = 120;

    assert!(!verify_near(&a, &b, &ScanConfig::new(vec![])));
}

#[test]
fn rejects_pair_when_dhash256_gate_fails() {
    let a = cached_file(1);
    let mut b = cached_file(2);
    b.dhash256[..6].fill(0xff); // 48 differing bits; default limit is 40.

    assert!(!verify_near(&a, &b, &ScanConfig::new(vec![])));
}

#[test]
fn rejects_pair_when_block_difference_gate_fails() {
    let a = cached_file(1);
    let mut b = cached_file(2);
    // Replace one 32x32 region (a watermark-sized local edit).
    for y in 0..32 {
        for x in 0..32 {
            b.gray256[y * 256 + x] = 255;
        }
    }

    assert!(
        max_block_mean_difference(&a.gray256, &b.gray256) > ScanConfig::new(vec![]).block_mean_max
    );
    assert!(!verify_near(&a, &b, &ScanConfig::new(vec![])));
}
