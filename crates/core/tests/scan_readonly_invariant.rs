//! Safety rule 1: a scan reads user files and nothing else, also when cancelled.

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

use dupdit_core::config::{MAX_IMAGE_FILE_BYTES, ScanConfig};
use dupdit_core::platform::default_platform;
use dupdit_core::version_match::{MatchPhase, find_version_groups_with_control};
use dupdit_core::walk::{walk_roots, walk_roots_with_control};
use dupdit_testkit::FolderFingerprint;
use dupdit_testkit::synth::{generate_photo, save_jpeg, save_png};
use tempfile::TempDir;

#[test]
fn a_complete_or_cancelled_scan_leaves_the_folder_untouched() {
    let dir = TempDir::new().unwrap();
    let cache = TempDir::new().unwrap();
    let photo = generate_photo(600, 450, 40_001);
    save_png(&dir.path().join("source.png"), &photo);
    save_jpeg(&dir.path().join("version.jpg"), &photo, 70);
    fs::copy(dir.path().join("source.png"), dir.path().join("copy.png")).unwrap();
    save_png(
        &dir.path().join("other.png"),
        &generate_photo(600, 450, 40_002),
    );
    fs::write(dir.path().join("broken.jpg"), vec![7u8; 20_000]).unwrap();

    let mut config = ScanConfig::new(vec![dir.path().to_path_buf()]);
    config.min_bytes = 0;
    config.cpu_threads = Some(2);
    let platform = default_platform();
    let before = FolderFingerprint::capture(dir.path()).unwrap();

    let stopped = walk_roots_with_control(&config, platform.as_ref(), || false);
    assert!(stopped.cancelled);
    let walked = walk_roots(&config, platform.as_ref());
    assert_eq!(walked.files.len(), 5);

    // Cancelled runs come first, so none of them is served by a warm cache.
    config.cache_path = Some(cache.path().join("cache.db"));
    for stop_at in [
        MatchPhase::Clustering,
        MatchPhase::Hashing,
        MatchPhase::Verifying,
    ] {
        let cancel = AtomicBool::new(false);
        let outcome =
            find_version_groups_with_control(&walked.files, &config, &cancel, &|phase, _, _| {
                if phase == stop_at {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        assert!(cancel.load(Ordering::Relaxed), "{stop_at:?} never reported");
        assert!(outcome.is_none(), "{stop_at:?} returned partial results");
        before.assert_unchanged(&FolderFingerprint::capture(dir.path()).unwrap());
    }

    let outcome = find_version_groups_with_control(
        &walked.files,
        &config,
        &AtomicBool::new(false),
        &|_, _, _| {},
    )
    .unwrap()
    .unwrap();
    assert_eq!(outcome.groups.len(), 1);
    before.assert_unchanged(&FolderFingerprint::capture(dir.path()).unwrap());
}

#[test]
fn scan_is_read_only_for_valid_and_over_200_mib_images() {
    use std::fs::OpenOptions;

    let dir = TempDir::new().unwrap();
    let valid = dir.path().join("under-limit.png");
    let oversized = dir.path().join("over-limit.jpg");
    save_png(&valid, &generate_photo(600, 450, 40_003));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&oversized)
        .unwrap()
        .set_len(MAX_IMAGE_FILE_BYTES + 1)
        .unwrap();

    let config = ScanConfig::new(vec![dir.path().to_path_buf()]);
    let platform = default_platform();
    let before = FolderFingerprint::capture(dir.path()).unwrap();
    let walked = walk_roots(&config, platform.as_ref());
    let outcome = dupdit_core::version_match::find_version_groups(&walked.files, &config).unwrap();

    assert_eq!(outcome.stats.pass1_decodes, 1);
    assert!(
        walked.skipped.iter().any(|item| {
            item.path == fs::canonicalize(&oversized).unwrap() && item.reason.contains("200 MiB")
        }),
        "oversized image must be skipped with a size-limit reason: {:#?}",
        walked.skipped
    );
    before.assert_unchanged(&FolderFingerprint::capture(dir.path()).unwrap());
}

#[test]
fn scan_readonly_invariant_covers_both_200_mib_size_boundaries() {
    use std::fs::OpenOptions;

    let dir = TempDir::new().unwrap();
    let at_limit = dir.path().join("at-limit.jpg");
    let over_limit = dir.path().join("over-limit.jpg");

    // Keep a valid JPEG header and sparse padding to test the inclusive size boundary.
    save_jpeg(&at_limit, &generate_photo(600, 450, 40_004), 80);
    OpenOptions::new()
        .write(true)
        .open(&at_limit)
        .unwrap()
        .set_len(MAX_IMAGE_FILE_BYTES)
        .unwrap();
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&over_limit)
        .unwrap()
        .set_len(MAX_IMAGE_FILE_BYTES + 1)
        .unwrap();

    let config = ScanConfig::new(vec![dir.path().to_path_buf()]);
    let platform = default_platform();
    let before = FolderFingerprint::capture(dir.path()).unwrap();
    let at_limit_before = fs::metadata(&at_limit).unwrap();
    let over_limit_before = fs::metadata(&over_limit).unwrap();
    let at_limit_mtime = at_limit_before.modified().unwrap();
    let over_limit_mtime = over_limit_before.modified().unwrap();
    let walked = walk_roots(&config, platform.as_ref());

    assert_eq!(walked.files.len(), 1);
    assert_eq!(walked.files[0].path, fs::canonicalize(&at_limit).unwrap());
    assert_eq!(walked.files[0].size, MAX_IMAGE_FILE_BYTES);
    assert_eq!(walked.skipped.len(), 1);
    assert_eq!(
        walked.skipped[0].path,
        fs::canonicalize(&over_limit).unwrap()
    );
    assert!(walked.skipped[0].reason.contains("200 MiB"));

    let outcome = dupdit_core::version_match::find_version_groups(&walked.files, &config).unwrap();
    assert_eq!(outcome.stats.pass1_decodes, 1);
    before.assert_unchanged(&FolderFingerprint::capture(dir.path()).unwrap());

    let at_limit_after = fs::metadata(&at_limit).unwrap();
    let over_limit_after = fs::metadata(&over_limit).unwrap();
    assert_eq!(at_limit_after.len(), MAX_IMAGE_FILE_BYTES);
    assert_eq!(over_limit_after.len(), MAX_IMAGE_FILE_BYTES + 1);
    assert_eq!(at_limit_after.modified().unwrap(), at_limit_mtime);
    assert_eq!(over_limit_after.modified().unwrap(), over_limit_mtime);
}
