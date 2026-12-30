//! Integration tests of the pHash + SSIM version-matching pipeline (ADR-020).
//!
//! These tests exercise the pipeline with the provisional default thresholds on
//! synthetic images. They prove the mechanics (normalization, exact fast path,
//! reference-based grouping, determinism); they are not a quality benchmark and
//! say nothing about the final thresholds.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use dupdit_core::config::{MAX_IMAGE_FILE_BYTES, ScanConfig};
use dupdit_core::decode::{MemoryBudget, decode_file};
use dupdit_core::normalize::luma_thumbnail;
use dupdit_core::ssim::compare_luma;
use dupdit_core::version_match::{
    MatchError, MatchOutcome, MatchPhase, MatchReason, VersionGroup, find_version_groups,
    find_version_groups_with_control,
};
use dupdit_core::walk::WalkedFile;
use dupdit_testkit::FolderFingerprint;
use dupdit_testkit::exif::inject_exif_app1;
use dupdit_testkit::synth::{
    encode_jpeg_bytes, generate_photo, generate_rgba_with_alpha, resize_rgb, rotate90_ccw,
    save_bmp, save_jpeg, save_png, save_rgba_png, save_webp,
};
use image::{Rgb, RgbImage, imageops};
use tempfile::TempDir;

fn walked(path: &Path) -> WalkedFile {
    let metadata = fs::metadata(path).unwrap();
    WalkedFile {
        path: path.to_path_buf(),
        size: metadata.len(),
        mtime: metadata.modified().unwrap(),
        ext: path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default(),
    }
}

fn walk_all(paths: &[&Path]) -> Vec<WalkedFile> {
    paths.iter().map(|p| walked(p)).collect()
}

fn config() -> ScanConfig {
    let mut config = ScanConfig::new(Vec::new());
    config.cpu_threads = Some(2);
    config
}

fn run(paths: &[&Path]) -> MatchOutcome {
    find_version_groups(&walk_all(paths), &config()).unwrap()
}

fn members(group: &VersionGroup) -> BTreeSet<PathBuf> {
    std::iter::once(group.reference.path.clone())
        .chain(group.members.iter().map(|m| m.image.path.clone()))
        .collect()
}

fn set(paths: &[&Path]) -> BTreeSet<PathBuf> {
    paths.iter().map(|p| p.to_path_buf()).collect()
}

fn size_of(path: &Path) -> u64 {
    fs::metadata(path).unwrap().len()
}

fn single_group(outcome: &MatchOutcome) -> &VersionGroup {
    assert_eq!(
        outcome.groups.len(),
        1,
        "expected exactly one group, got {:#?}",
        outcome.groups
    );
    &outcome.groups[0]
}

/// Mean SSIM of two files computed through the public pipeline pieces.
fn ssim_of(a: &Path, b: &Path, config: &ScanConfig) -> f64 {
    let budget = MemoryBudget::new(64 * 1024 * 1024);
    let decode = |p: &Path| {
        luma_thumbnail(
            &decode_file(p, &budget).unwrap(),
            config.matching.ssim_max_dim,
        )
    };
    compare_luma(&decode(a), &decode(b), &config.matching).unwrap()
}

#[test]
fn jpeg_recompression_at_several_qualities_forms_one_group() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(960, 720, 11);
    let original = dir.path().join("original.png");
    let q90 = dir.path().join("q90.jpg");
    let q60 = dir.path().join("q60.jpg");
    let q30 = dir.path().join("q30.jpg");
    let twice = dir.path().join("recompressed-twice.jpg");
    save_png(&original, &base);
    save_jpeg(&q90, &base, 90);
    save_jpeg(&q60, &base, 60);
    save_jpeg(&q30, &base, 30);
    let decoded_q60 = image::open(&q60).unwrap().to_rgb8();
    save_jpeg(&twice, &decoded_q60, 40);

    let all = [&original, &q90, &q60, &q30, &twice].map(|p| p.as_path());
    let outcome = run(&all);
    let group = single_group(&outcome);
    assert_eq!(members(group), set(&all));
    assert!(outcome.skipped.is_empty());
    // Same pixel count: the heaviest file is the reference.
    let heaviest = all.iter().max_by_key(|p| size_of(p)).unwrap();
    assert_eq!(group.reference.path, **heaviest);
    assert!(
        group
            .members
            .iter()
            .all(|m| matches!(m.reason, MatchReason::PhashSsim { .. }))
    );
}

#[test]
fn downscaled_versions_join_the_highest_resolution_reference() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(1280, 960, 12);
    let original = dir.path().join("full.png");
    let half = dir.path().join("half.jpg");
    let rounded = dir.path().join("odd-width.jpg");
    let small = dir.path().join("small.png");
    save_png(&original, &base);
    save_jpeg(&half, &resize_rgb(&base, 640, 480), 85);
    // 801 instead of 800: a typical rounding difference after resize.
    save_jpeg(&rounded, &resize_rgb(&base, 801, 600), 80);
    save_png(&small, &resize_rgb(&base, 320, 240));

    let all = [&original, &half, &rounded, &small].map(|p| p.as_path());
    let outcome = run(&all);
    let group = single_group(&outcome);
    assert_eq!(members(group), set(&all));
    assert_eq!(group.reference.path, original);
    assert_eq!((group.reference.width, group.reference.height), (1280, 960));
}

#[test]
fn format_conversions_png_jpeg_webp_bmp_form_one_group() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(800, 600, 13);
    let png = dir.path().join("a.png");
    let jpg = dir.path().join("a.jpg");
    let webp = dir.path().join("a.webp");
    let bmp = dir.path().join("a.bmp");
    save_png(&png, &base);
    save_jpeg(&jpg, &base, 95);
    save_webp(&webp, &base);
    save_bmp(&bmp, &base);

    let all = [&png, &jpg, &webp, &bmp].map(|p| p.as_path());
    let outcome = run(&all);
    assert_eq!(members(single_group(&outcome)), set(&all));
}

#[test]
fn combined_downscale_recompression_and_format_change_still_matches() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(1600, 1200, 14);
    let original = dir.path().join("original.png");
    let chain = dir.path().join("platform-copy.webp");
    save_png(&original, &base);
    // Platform-style chain: JPEG q70 -> resize -> JPEG q50 -> lossless WebP container.
    let step1 = image::load_from_memory(&encode_jpeg_bytes(&base, 70))
        .unwrap()
        .to_rgb8();
    let step2 = resize_rgb(&step1, 720, 540);
    let step3 = image::load_from_memory(&encode_jpeg_bytes(&step2, 50))
        .unwrap()
        .to_rgb8();
    save_webp(&chain, &step3);

    let outcome = run(&[&original, &chain]);
    let group = single_group(&outcome);
    assert_eq!(group.reference.path, original);
    assert!(matches!(
        group.members[0].reason,
        MatchReason::PhashSsim { ssim, .. } if ssim > 0.9
    ));
}

#[test]
fn byte_identical_copy_is_decoded_once_and_still_joins_a_recompressed_version() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(900, 675, 15);
    let original = dir.path().join("a.png");
    let copy = dir.path().join("a copy.png");
    let recompressed = dir.path().join("a.jpg");
    save_png(&original, &base);
    fs::copy(&original, &copy).unwrap();
    save_jpeg(&recompressed, &base, 60);

    let outcome = run(&[&original, &copy, &recompressed]);
    let group = single_group(&outcome);
    assert_eq!(members(group), set(&[&original, &copy, &recompressed]));
    assert_eq!(outcome.stats.exact_clusters, 1);
    assert_eq!(
        outcome.stats.pass1_decodes, 2,
        "the identical pair shares one decode"
    );

    let exact: Vec<_> = group
        .members
        .iter()
        .filter(|m| m.reason == MatchReason::ByteIdentical)
        .collect();
    let near: Vec<_> = group
        .members
        .iter()
        .filter(|m| matches!(m.reason, MatchReason::PhashSsim { .. }))
        .collect();
    // Either PNG may rank first; the other is its byte-identical copy.
    assert_eq!(exact.len(), 1);
    assert_eq!(near.len(), 1);
    assert_eq!(
        exact[0].image.path,
        if group.reference.path == original {
            &copy
        } else {
            &original
        }
        .clone()
    );
    assert_eq!(near[0].image.path, recompressed);
}

#[test]
fn identical_copies_of_a_lower_ranked_version_all_join_the_reference() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(1000, 750, 16);
    let reference = dir.path().join("big.png");
    let small = dir.path().join("small.jpg");
    let small_copy = dir.path().join("small-copy.jpg");
    save_png(&reference, &base);
    save_jpeg(&small, &resize_rgb(&base, 600, 450), 80);
    fs::copy(&small, &small_copy).unwrap();

    let outcome = run(&[&reference, &small, &small_copy]);
    let group = single_group(&outcome);
    assert_eq!(group.reference.path, reference);
    assert_eq!(group.members.len(), 2);
    // Both copies verified through the same decode, so they carry the same scores.
    assert_eq!(group.members[0].reason, group.members[1].reason);
    assert!(matches!(
        group.members[0].reason,
        MatchReason::PhashSsim { .. }
    ));
}

#[test]
fn identical_copies_alone_still_form_a_group() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(640, 480, 17);
    let a = dir.path().join("a.png");
    let b = dir.path().join("b.png");
    let unrelated = dir.path().join("other.png");
    save_png(&a, &base);
    fs::copy(&a, &b).unwrap();
    save_png(&unrelated, &generate_photo(640, 480, 18));

    let outcome = run(&[&a, &b, &unrelated]);
    let group = single_group(&outcome);
    assert_eq!(members(group), set(&[&a, &b]));
    assert_eq!(group.members[0].reason, MatchReason::ByteIdentical);
}

#[test]
fn transparent_png_matches_its_version_flattened_onto_white() {
    let dir = TempDir::new().unwrap();
    let rgba = generate_rgba_with_alpha(640, 480, 19);
    let transparent = dir.path().join("transparent.png");
    let flattened = dir.path().join("flattened.png");
    let on_black = dir.path().join("on-black.png");
    save_rgba_png(&transparent, &rgba);

    let flatten = |background: u8| {
        let mut out = RgbImage::new(rgba.width(), rgba.height());
        for (x, y, px) in out.enumerate_pixels_mut() {
            let src = rgba.get_pixel(x, y);
            let alpha = u16::from(src[3]);
            let blend = |c: u8| {
                ((u16::from(c) * alpha + u16::from(background) * (255 - alpha) + 127) / 255) as u8
            };
            *px = Rgb([blend(src[0]), blend(src[1]), blend(src[2])]);
        }
        out
    };
    save_png(&flattened, &flatten(255));
    save_png(&on_black, &flatten(0));

    let outcome = run(&[&transparent, &flattened]);
    assert_eq!(
        members(single_group(&outcome)),
        set(&[&transparent, &flattened])
    );

    // The background is one fixed constant (white): a black flatten is a different image.
    let wrong = ssim_of(&transparent, &on_black, &config());
    let right = ssim_of(&transparent, &flattened, &config());
    assert!(right > 0.99, "{right}");
    assert!(wrong < right - 0.05, "black {wrong} vs white {right}");
}

#[test]
fn exif_rotated_jpeg_matches_the_version_with_baked_pixels() {
    let dir = TempDir::new().unwrap();
    // The displayed image is portrait. The stored JPEG is landscape plus Orientation 6.
    let displayed = generate_photo(480, 640, 20);
    let baked = dir.path().join("baked.png");
    let tagged = dir.path().join("tagged.jpg");
    let untagged = dir.path().join("untagged.jpg");
    save_png(&baked, &displayed);
    let stored = rotate90_ccw(&displayed);
    assert_eq!((stored.width(), stored.height()), (640, 480));
    let bytes = encode_jpeg_bytes(&stored, 92);
    fs::write(&tagged, inject_exif_app1(&bytes, Some(6), None, None)).unwrap();
    fs::write(&untagged, &bytes).unwrap();

    let budget = MemoryBudget::new(64 * 1024 * 1024);
    let decoded = decode_file(&tagged, &budget).unwrap();
    assert_eq!((decoded.width, decoded.height), (480, 640));

    let outcome = run(&[&baked, &tagged]);
    assert_eq!(members(single_group(&outcome)), set(&[&baked, &tagged]));

    // Without the tag the same pixels are a landscape image: different aspect, no match.
    let outcome = run(&[&baked, &untagged]);
    assert!(outcome.groups.is_empty(), "{:#?}", outcome.groups);
}

#[test]
fn unrelated_images_with_the_same_size_and_structure_do_not_group() {
    let dir = TempDir::new().unwrap();
    let mut paths = Vec::new();
    for seed in 100..108 {
        let path = dir.path().join(format!("different-{seed}.png"));
        save_png(&path, &generate_photo(640, 480, seed));
        paths.push(path);
    }
    let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let outcome = run(&refs);
    assert!(outcome.groups.is_empty(), "{:#?}", outcome.groups);
}

/// Blurs progressively: A (sharp) ~ B (soft) ~ C (softer) while A !~ C.
#[test]
fn similarity_chain_is_not_grouped_transitively() {
    let dir = TempDir::new().unwrap();
    let sharp = generate_photo(600, 450, 21);
    // A is a BMP so that, at equal resolution, it is the heaviest file and ranks first.
    let a = dir.path().join("a.bmp");
    let b = dir.path().join("b.png");
    let c = dir.path().join("c.png");
    save_bmp(&a, &sharp);
    save_png(&b, &imageops::blur(&sharp, 3.0));
    save_png(&c, &imageops::blur(&sharp, 9.0));

    let mut config = config();
    config.matching.phash_max_distance = 64; // every pair is a candidate
    let (ab, bc, ac) = (
        ssim_of(&a, &b, &config),
        ssim_of(&b, &c, &config),
        ssim_of(&a, &c, &config),
    );
    assert!(
        ac < ab.min(bc),
        "fixture must form a chain: ab={ab} bc={bc} ac={ac}"
    );
    config.matching.ssim_min_score = (ac + ab.min(bc)) / 2.0;

    let outcome = find_version_groups(&walk_all(&[&a, &b, &c]), &config).unwrap();
    let group = single_group(&outcome);
    // A ranks first and B verifies against it; C verifies against B but not against A.
    assert_eq!(group.reference.path, a);
    assert_eq!(members(group), set(&[&a, &b]));
}

#[test]
fn grouping_is_independent_of_input_order() {
    let dir = TempDir::new().unwrap();
    let one = generate_photo(960, 720, 31);
    let two = generate_photo(800, 600, 32);
    let lone = generate_photo(700, 500, 33);
    let files: Vec<PathBuf> = [
        ("one.png", &one, 0u8),
        ("one-q50.jpg", &one, 50),
        ("one-small.jpg", &resize_rgb(&one, 480, 360), 80),
        ("two.png", &two, 0),
        ("two-q40.jpg", &two, 40),
        ("lone.png", &lone, 0),
    ]
    .iter()
    .map(|(name, image, quality)| {
        let path = dir.path().join(name);
        if *quality == 0 {
            save_png(&path, image);
        } else {
            save_jpeg(&path, image, *quality);
        }
        path
    })
    .collect();
    let copy = dir.path().join("two copy.png");
    fs::copy(dir.path().join("two.png"), &copy).unwrap();
    let broken = dir.path().join("broken.jpg");
    fs::write(&broken, b"\xFF\xD8\xFF\xE0 not really a jpeg").unwrap();

    let mut all = files;
    all.push(copy);
    all.push(broken);
    let reference = find_version_groups(
        &all.iter().map(|p| walked(p)).collect::<Vec<_>>(),
        &config(),
    )
    .unwrap();
    assert_eq!(reference.groups.len(), 2, "{:#?}", reference.groups);
    assert_eq!(reference.skipped.len(), 1);

    let mut orders = vec![all.iter().rev().cloned().collect::<Vec<_>>()];
    for shift in 1..all.len() {
        let mut rotated = all.clone();
        rotated.rotate_left(shift);
        orders.push(rotated);
    }
    for order in orders {
        let outcome = find_version_groups(
            &order.iter().map(|p| walked(p)).collect::<Vec<_>>(),
            &config(),
        )
        .unwrap();
        assert_eq!(outcome.groups, reference.groups, "order: {order:?}");
        assert_eq!(outcome.skipped, reference.skipped);
    }
}

#[test]
fn undecodable_oversized_and_tiny_files_are_skipped_without_stopping_the_scan() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(800, 600, 41);
    let good_a = dir.path().join("good.png");
    let good_b = dir.path().join("good.jpg");
    save_png(&good_a, &base);
    save_jpeg(&good_b, &base, 70);

    let garbage = dir.path().join("garbage.jpg");
    fs::write(&garbage, b"definitely not an image").unwrap();
    let truncated = dir.path().join("truncated.png");
    let bytes = fs::read(&good_a).unwrap();
    fs::write(&truncated, &bytes[..bytes.len() / 3]).unwrap();
    let tiny = dir.path().join("tiny.png");
    save_png(&tiny, &generate_photo(120, 90, 42));
    let oversized = dir.path().join("oversized.jpg");
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&oversized)
        .unwrap()
        .set_len(MAX_IMAGE_FILE_BYTES + 1)
        .unwrap();
    let missing = dir.path().join("vanished.png");

    let mut inputs = walk_all(&[&good_a, &good_b, &garbage, &truncated, &tiny, &oversized]);
    inputs.push(WalkedFile {
        path: missing.clone(),
        size: 4096,
        mtime: std::time::SystemTime::UNIX_EPOCH,
        ext: "png".into(),
    });
    let outcome = find_version_groups(&inputs, &config()).unwrap();

    assert_eq!(members(single_group(&outcome)), set(&[&good_a, &good_b]));
    let reasons: std::collections::BTreeMap<_, _> = outcome
        .skipped
        .iter()
        .map(|s| (s.path.clone(), s.reason.clone()))
        .collect();
    assert_eq!(reasons.len(), 5, "{reasons:#?}");
    assert!(reasons[&garbage].starts_with("decode error"));
    assert!(reasons[&truncated].starts_with("decode error"));
    assert!(reasons[&tiny].contains("short side below minimum"));
    assert!(reasons[&oversized].contains("200 MiB"));
    assert!(reasons[&missing].contains("cannot resolve path"));
}

#[test]
fn the_same_file_given_twice_is_counted_once() {
    let dir = TempDir::new().unwrap();
    let a = dir.path().join("a.png");
    save_png(&a, &generate_photo(640, 480, 51));
    let direct = walked(&a);
    let mut via_dots = direct.clone();
    via_dots.path = dir.path().join(".").join("a.png");
    let outcome = find_version_groups(&[direct, via_dots], &config()).unwrap();
    assert!(outcome.groups.is_empty());
    assert_eq!(outcome.stats.pass1_decodes, 1);
}

#[test]
fn matching_never_modifies_the_scanned_files() {
    let dir = TempDir::new().unwrap();
    let base = generate_photo(640, 480, 61);
    let a = dir.path().join("a.png");
    let b = dir.path().join("b.jpg");
    save_png(&a, &base);
    save_jpeg(&b, &base, 75);
    fs::write(dir.path().join("junk.jpg"), b"junk").unwrap();

    let before = FolderFingerprint::capture(dir.path()).unwrap();
    let all: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| walked(&e.unwrap().path()))
        .collect();
    let outcome = find_version_groups(&all, &config()).unwrap();
    assert_eq!(outcome.groups.len(), 1);
    FolderFingerprint::capture(dir.path())
        .unwrap()
        .assert_unchanged(&before);
}

#[test]
fn embedded_icc_profile_is_currently_ignored() {
    // Documented limitation (see `normalize`): samples are treated as sRGB and the
    // profile does not change the decoded pixels. This test pins that behaviour so a
    // future color-management change is a deliberate, visible decision.
    let dir = TempDir::new().unwrap();
    let image = generate_photo(320, 240, 71);
    let plain = dir.path().join("plain.png");
    let profiled = dir.path().join("profiled.png");
    save_png(&plain, &image);

    let mut info = png::Info::with_size(320, 240);
    info.color_type = png::ColorType::Rgb;
    info.bit_depth = png::BitDepth::Eight;
    info.icc_profile = Some(std::borrow::Cow::Owned(vec![0x42; 256]));
    let mut encoder = png::Encoder::with_info(
        std::io::BufWriter::new(fs::File::create(&profiled).unwrap()),
        info,
    )
    .unwrap();
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(image.as_raw()).unwrap();
    writer.finish().unwrap();
    assert!(
        fs::read(&profiled)
            .unwrap()
            .windows(4)
            .any(|w| w == b"iCCP"),
        "fixture must really carry an iCCP chunk"
    );

    let budget = MemoryBudget::new(32 * 1024 * 1024);
    let with_profile = decode_file(&profiled, &budget).unwrap();
    let without = decode_file(&plain, &budget).unwrap();
    assert_eq!(with_profile, without);
}

#[test]
fn invalid_thresholds_are_rejected_before_any_file_is_touched() {
    let mut config = config();
    config.matching.ssim_max_dim = 4096;
    config.matching.phash_max_distance = 99;
    let error = find_version_groups(&[], &config).unwrap_err();
    let MatchError::InvalidThresholds(message) = error;
    assert!(message.contains("matching.ssim_max_dim"));
    assert!(message.contains("matching.phash_max_distance"));
}

/// Three files: an original, a JPEG recompression of it (one group) and an unrelated photo.
fn versions_and_a_stranger(dir: &Path) -> [PathBuf; 3] {
    let base = generate_photo(640, 480, 21);
    let paths = [
        dir.join("original.png"),
        dir.join("recompressed.jpg"),
        dir.join("stranger.png"),
    ];
    save_png(&paths[0], &base);
    save_jpeg(&paths[1], &base, 70);
    save_png(&paths[2], &generate_photo(640, 480, 22));
    paths
}

fn walk_paths(paths: &[PathBuf]) -> Vec<WalkedFile> {
    paths.iter().map(|p| walked(p)).collect()
}

#[test]
fn control_variant_matches_the_plain_entry_point() {
    let dir = TempDir::new().unwrap();
    let files = walk_paths(&versions_and_a_stranger(dir.path()));
    let plain = find_version_groups(&files, &config()).unwrap();
    let controlled =
        find_version_groups_with_control(&files, &config(), &AtomicBool::new(false), &|_, _, _| {})
            .unwrap()
            .expect("not cancelled");
    assert_eq!(plain.groups, controlled.groups);
    assert_eq!(single_group(&controlled).len(), 2);
}

#[test]
fn a_cancel_flag_set_up_front_returns_none() {
    let dir = TempDir::new().unwrap();
    let files = walk_paths(&versions_and_a_stranger(dir.path()));
    let outcome =
        find_version_groups_with_control(&files, &config(), &AtomicBool::new(true), &|_, _, _| {})
            .unwrap();
    assert!(outcome.is_none());
}

#[test]
fn progress_covers_every_phase_and_ends_complete() {
    let dir = TempDir::new().unwrap();
    let files = walk_paths(&versions_and_a_stranger(dir.path()));
    let events = Mutex::new(Vec::new());
    find_version_groups_with_control(&files, &config(), &AtomicBool::new(false), &|p, d, t| {
        events.lock().unwrap().push((p, d, t));
    })
    .unwrap()
    .expect("not cancelled");
    let events = events.into_inner().unwrap();

    assert_eq!(events.first(), Some(&(MatchPhase::Clustering, 0, 3)));
    assert_eq!(events.last(), Some(&(MatchPhase::Verifying, 3, 3)));
    let hashing: Vec<_> = events
        .iter()
        .filter(|(phase, _, _)| *phase == MatchPhase::Hashing)
        .collect();
    assert!(hashing.iter().all(|(_, done, total)| done <= total));
    assert_eq!(hashing.iter().map(|(_, done, _)| *done).max(), Some(3));
}

#[test]
fn cancel_raised_while_hashing_returns_none() {
    let dir = TempDir::new().unwrap();
    let files = walk_paths(&versions_and_a_stranger(dir.path()));
    let cancel = AtomicBool::new(false);
    let outcome =
        find_version_groups_with_control(&files, &config(), &cancel, &|phase, done, _| {
            if phase == MatchPhase::Hashing && done >= 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
    assert!(outcome.is_none(), "no partial groups after a cancel");
}

#[test]
fn cancel_raised_while_verifying_returns_none() {
    let dir = TempDir::new().unwrap();
    let files = walk_paths(&versions_and_a_stranger(dir.path()));
    let cancel = AtomicBool::new(false);
    let outcome = find_version_groups_with_control(&files, &config(), &cancel, &|phase, _, _| {
        if phase == MatchPhase::Verifying {
            cancel.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(outcome.is_none(), "no partial groups after a cancel");
}

/// Replaces a file's bytes with same-length garbage and restores its mtime, so
/// anything that still reads the file content would fail to decode it.
fn corrupt_in_place(path: &Path, fill: u8) {
    let metadata = fs::metadata(path).unwrap();
    fs::write(path, vec![fill; metadata.len() as usize]).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(metadata.modified().unwrap())
        .unwrap();
}

#[test]
fn warm_cache_rescan_does_not_decode_unchanged_files_and_gives_the_same_groups() {
    let dir = TempDir::new().unwrap();
    let paths = versions_and_a_stranger(dir.path());
    let files = walk_paths(&paths);
    let mut cached = config();
    cached.cache_path = Some(dir.path().join("cache.db"));

    let uncached = find_version_groups(&files, &config()).unwrap();
    let cold = find_version_groups(&files, &cached).unwrap();
    // Pass 1 decodes all three files and fills the cache; pass 2 then reads its luma
    // images from it, so even a cold scan decodes no file twice.
    assert!(cold.stats.pass2_decodes > 0, "{:?}", cold.stats);
    assert_eq!(cold.stats.cache_hits, cold.stats.pass2_decodes);
    assert_eq!(
        cold.groups, uncached.groups,
        "the cache must not change results"
    );
    assert!(cold.skipped.is_empty(), "{:?}", cold.skipped);

    // Garbage with the same size and mtime: only the cache can still answer.
    for (index, path) in paths.iter().enumerate() {
        corrupt_in_place(path, index as u8 + 1);
    }
    let warm = find_version_groups(&files, &cached).unwrap();
    assert_eq!(
        warm.stats.cache_hits,
        3 + warm.stats.pass2_decodes,
        "all three pass-1 images and every pass-2 luma image come from the cache: {:?}",
        warm.stats
    );
    assert_eq!(warm.groups, cold.groups);
    assert!(warm.skipped.is_empty(), "{:?}", warm.skipped);
}

#[test]
fn a_changed_file_is_decoded_again_and_unchanged_files_still_hit_the_cache() {
    let dir = TempDir::new().unwrap();
    let paths = versions_and_a_stranger(dir.path());
    let mut cached = config();
    cached.cache_path = Some(dir.path().join("cache.db"));
    find_version_groups(&walk_paths(&paths), &cached).unwrap();

    // The recompression is replaced by an unrelated photo (new size and mtime).
    save_png(&paths[1], &generate_photo(640, 480, 23));
    let outcome = find_version_groups(&walk_paths(&paths), &cached).unwrap();
    assert!(outcome.groups.is_empty(), "{:#?}", outcome.groups);
    assert!(outcome.stats.cache_hits >= 2, "{:?}", outcome.stats);
}

#[test]
fn an_unusable_cache_path_is_reported_and_the_scan_still_completes() {
    let dir = TempDir::new().unwrap();
    let files = walk_paths(&versions_and_a_stranger(dir.path()));
    let mut broken = config();
    // A directory cannot be opened as a database.
    broken.cache_path = Some(dir.path().to_path_buf());

    let outcome = find_version_groups(&files, &broken).unwrap();
    assert_eq!(single_group(&outcome).len(), 2);
    let warning = outcome
        .skipped
        .iter()
        .find(|item| item.path == dir.path())
        .expect("a cache that cannot be opened must be reported");
    assert!(warning.reason.starts_with("cache:"), "{}", warning.reason);
}
