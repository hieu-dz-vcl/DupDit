//! Synthetic hard-negative mechanism tests; not a real-world benchmark.
//!
//! The current ScanConfig defaults are provisional. These tests do not tune or
//! endorse pHash/SSIM thresholds; out-of-scope variants are observed, not judged.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use dupdit_core::config::ScanConfig;
use dupdit_core::decode::{MemoryBudget, decode_file};
use dupdit_core::normalize::luma_thumbnail;
use dupdit_core::ssim::compare_luma;
use dupdit_core::version_match::{MatchOutcome, VersionGroup, find_version_groups};
use dupdit_core::walk::WalkedFile;
use dupdit_testkit::hard_negatives::{HardNegativeKind, build_hard_negative_suite};
use dupdit_testkit::synth::{generate_photo, save_bmp, save_jpeg, save_png};
use image::imageops;
use tempfile::TempDir;

fn walked(path: &Path) -> WalkedFile {
    let metadata = fs::metadata(path).unwrap();
    WalkedFile {
        path: path.to_path_buf(),
        size: metadata.len(),
        mtime: metadata.modified().unwrap(),
        ext: path
            .extension()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase(),
    }
}

fn run(paths: &[PathBuf], config: &ScanConfig) -> MatchOutcome {
    let files: Vec<_> = paths.iter().map(|path| walked(path)).collect();
    find_version_groups(&files, config).expect("matching should complete without panic/error")
}

fn group_members(group: &VersionGroup) -> BTreeSet<PathBuf> {
    std::iter::once(group.reference.path.clone())
        .chain(group.members.iter().map(|member| member.image.path.clone()))
        .collect()
}

fn ssim_between(a: &Path, b: &Path, config: &ScanConfig) -> f64 {
    let budget = MemoryBudget::new(config.mem_budget_bytes);
    let decode = |path: &Path| {
        luma_thumbnail(
            &decode_file(path, &budget).unwrap(),
            config.matching.ssim_max_dim,
        )
    };
    compare_luma(&decode(a), &decode(b), &config.matching).unwrap()
}

#[test]
fn synthetic_hard_negatives_are_stable_and_do_not_chain() {
    let suite = build_hard_negative_suite();
    let mut config = ScanConfig::new(vec![suite.dir.path().to_path_buf()]);
    config.cpu_threads = Some(2);

    let paths: Vec<_> = suite
        .pairs
        .iter()
        .flat_map(|pair| [pair.left.clone(), pair.right.clone()])
        .collect();
    let first = run(&paths, &config);
    let second = run(&paths, &config);

    assert_eq!(
        first.groups, second.groups,
        "matching must be deterministic"
    );
    assert_eq!(first.skipped, second.skipped);
    assert!(
        first.skipped.is_empty(),
        "fixtures should decode: {:#?}",
        first.skipped
    );

    for pair in suite
        .pairs
        .iter()
        .filter(|pair| pair.kind == HardNegativeKind::InScopeDifferentContent)
    {
        assert!(
            first.groups.iter().all(|group| {
                let members = group_members(group);
                !members.contains(&pair.left) || !members.contains(&pair.right)
            }),
            "different-content hard negative was grouped: {}",
            pair.label
        );
    }

    assert_eq!(
        suite
            .pairs
            .iter()
            .filter(|pair| pair.kind == HardNegativeKind::OutOfScopeTransformation)
            .count(),
        3
    );
}

#[test]
fn synthetic_positive_variants_survive_resize_and_jpeg_recompression() {
    let suite = build_hard_negative_suite();
    let mut config = ScanConfig::new(vec![suite.dir.path().to_path_buf()]);
    config.cpu_threads = Some(2);

    for pair in suite
        .pairs
        .iter()
        .filter(|pair| pair.kind == HardNegativeKind::InScopePositiveVariant)
    {
        let outcome = run(&[pair.left.clone(), pair.right.clone()], &config);
        assert_eq!(outcome.skipped.len(), 0, "{}", pair.label);
        assert_eq!(outcome.groups.len(), 1, "{}", pair.label);
        assert_eq!(outcome.groups[0].len(), 2, "{}", pair.label);
    }
}

#[test]
fn synthetic_similarity_chain_uses_reference_matching_not_transitive_closure() {
    let dir = TempDir::new().unwrap();
    let source = generate_photo(600, 450, 30_001);
    let a = dir.path().join("chain-a.bmp");
    let b = dir.path().join("chain-b.png");
    let c = dir.path().join("chain-c.png");
    save_bmp(&a, &source);
    save_png(&b, &imageops::blur(&source, 3.0));
    save_png(&c, &imageops::blur(&source, 9.0));

    let mut config = ScanConfig::new(vec![dir.path().to_path_buf()]);
    config.cpu_threads = Some(2);
    config.matching.phash_max_distance = 64;
    let ab = ssim_between(&a, &b, &config);
    let bc = ssim_between(&b, &c, &config);
    let ac = ssim_between(&a, &c, &config);
    assert!(
        ac < ab.min(bc),
        "fixture must form a chain: {ab}, {bc}, {ac}"
    );
    config.matching.ssim_min_score = (ac + ab.min(bc)) / 2.0;

    let outcome = run(&[a.clone(), b.clone(), c.clone()], &config);
    assert_eq!(outcome.groups.len(), 1);
    let expected: BTreeSet<_> = [a.clone(), b.clone()].into_iter().collect();
    assert_eq!(group_members(&outcome.groups[0]), expected);
    assert!(!group_members(&outcome.groups[0]).contains(&c));
}

/// With the default radius these pairs never get past pHash, so this test opens
/// pHash completely to make sure SSIM itself sees and rejects them.
#[test]
fn different_content_negatives_are_also_rejected_by_ssim() {
    let suite = build_hard_negative_suite();
    let versions = TempDir::new().unwrap();
    let mut config = ScanConfig::new(vec![suite.dir.path().to_path_buf()]);
    config.cpu_threads = Some(2);
    config.matching.phash_max_distance = 64;

    for (index, pair) in suite
        .pairs
        .iter()
        .filter(|pair| pair.kind == HardNegativeKind::InScopeDifferentContent)
        .enumerate()
    {
        let outcome = run(&[pair.left.clone(), pair.right.clone()], &config);
        assert_eq!(outcome.stats.ssim_comparisons, 1, "{}", pair.label);
        assert!(outcome.groups.is_empty(), "{}", pair.label);

        let version = versions.path().join(format!("version-{index}.jpg"));
        save_jpeg(&version, &image::open(&pair.left).unwrap().to_rgb8(), 70);
        let same = ssim_between(&pair.left, &version, &config);
        let different = ssim_between(&pair.left, &pair.right, &config);
        assert!(different < same, "{different} >= {same}: {}", pair.label);
    }
}
