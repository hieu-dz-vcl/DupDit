use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;

use crate::exif::inject_exif_app1;
use crate::synth::{
    encode_jpeg_bytes, generate_gray16, generate_photo, generate_sparse_graphic, resize_gray16,
    resize_rgb, rotate90_cw, save_jpeg, save_png, save_tiff_gray16, save_webp,
};

/// Expected match relationship for an acceptance-suite group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuiteMatchKind {
    Exact,
    Near,
}

/// Ground-truth group expected by SPEC section 8.
///
/// `members[0]` is the expected reference image (leftmost column).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedGroup {
    pub label: &'static str,
    pub kind: SuiteMatchKind,
    pub members: Vec<PathBuf>,
}

/// Temporary directory populated with synthetic images covering SPEC section 8,
/// along with ground-truth expectations.
pub struct AcceptanceSuite {
    pub dir: TempDir,
    pub expected_groups: Vec<ExpectedGroup>,
    pub must_not_group: Vec<(PathBuf, PathBuf, &'static str)>,
    pub expected_skipped: Vec<PathBuf>,
    /// Revision pair where SPEC does not mandate grouping or separating.
    pub revision_pair_info: (PathBuf, PathBuf),
}

/// Builds the SPEC section 8 acceptance test suite inside a new temporary directory.
pub fn build_acceptance_suite() -> AcceptanceSuite {
    let dir = TempDir::new().expect("failed to create temp dir for acceptance suite");
    let root = dir.path();

    let mut expected_groups = Vec::new();
    let mut must_not_group = Vec::new();
    let mut expected_skipped = Vec::new();

    // Case 1: Original 2000x1500 JPG and 600x450 JPG with EXIF -> same group, 2000x1500 left.
    let c1_orig = root.join("case1_orig_2000x1500.jpg");
    let c1_small = root.join("case1_small_600x450_exif.jpg");
    let photo1 = generate_photo(2000, 1500, 101);
    save_jpeg(&c1_orig, &photo1, 90);
    let photo1_small_bytes = encode_jpeg_bytes(&resize_rgb(&photo1, 600, 450), 92);
    let photo1_small_exif = inject_exif_app1(
        &photo1_small_bytes,
        Some(1),
        Some("TestCam"),
        Some("2025:01:02 03:04:05"),
    );
    fs::write(&c1_small, photo1_small_exif).unwrap();
    expected_groups.push(ExpectedGroup {
        label: "orig 2000x1500 vs small 600x450 with EXIF",
        kind: SuiteMatchKind::Near,
        members: vec![c1_orig, c1_small],
    });

    // Case 2: WebP 2000x1500 (lighter) vs JPG 1200x900 (heavier) -> WebP wins by resolution.
    // Note: use a smooth photo so lossless WebP is much smaller than high-quality JPG.
    let c2_webp = root.join("case2_2000x1500.webp");
    let c2_jpg = root.join("case2_1200x900.jpg");
    let photo2 = generate_photo(2000, 1500, 202);
    save_webp(&c2_webp, &photo2);
    let photo2_small = resize_rgb(&photo2, 1200, 900);
    save_jpeg(&c2_jpg, &photo2_small, 100);
    // Ensure the resolution-beats-size scenario actually exercises size inversion if possible.
    expected_groups.push(ExpectedGroup {
        label: "WebP 2000x1500 vs JPG 1200x900",
        kind: SuiteMatchKind::Near,
        members: vec![c2_webp, c2_jpg],
    });

    // Case 3: Byte-identical files with Vietnamese accents, quotes (on non-Windows), and '&'.
    let c3_a = root.join("case3_ảnh gốc & bản đẹp.jpg");
    let c3_b_name = if cfg!(windows) {
        "case3_bản sao 'nháy đơn' & copy.jpg"
    } else {
        "case3_bản sao 'nháy đơn' \"nháy kép\" & copy.jpg"
    };
    let c3_b = root.join(c3_b_name);
    let photo3 = generate_photo(640, 480, 303);
    let photo3_bytes = encode_jpeg_bytes(&photo3, 90);
    fs::write(&c3_a, &photo3_bytes).unwrap();
    fs::write(&c3_b, &photo3_bytes).unwrap();
    expected_groups.push(ExpectedGroup {
        label: "byte-identical with Vietnamese and special filename chars",
        kind: SuiteMatchKind::Exact,
        members: vec![c3_a, c3_b],
    });

    // Case 4: Two visually similar structured graphics with different interior content.
    let c4_a = root.join("case4_graphic_a.png");
    let c4_b = root.join("case4_graphic_b.png");
    let graphic_a = generate_sparse_graphic(1200, 900, 404, None);
    let graphic_b = generate_sparse_graphic(1200, 900, 405, None);
    save_png(&c4_a, &graphic_a);
    save_png(&c4_b, &graphic_b);
    must_not_group.push((
        c4_a,
        c4_b,
        "different graphics with similar framing but different content",
    ));

    // Case 5: Same source image in two resolutions (PNG full vs JPG 50%).
    let c5_png = root.join("case5_graphic_full.png");
    let c5_jpg = root.join("case5_graphic_half.jpg");
    let graphic5 = generate_sparse_graphic(1600, 1200, 505, None);
    save_png(&c5_png, &graphic5);
    save_jpeg(&c5_jpg, &resize_rgb(&graphic5, 800, 600), 90);
    expected_groups.push(ExpectedGroup {
        label: "same graphic PNG full vs JPG 50%",
        kind: SuiteMatchKind::Near,
        members: vec![c5_png, c5_jpg],
    });

    // Case 6: TIFF 16-bit grayscale: original + downscaled copy + unrelated TIFF 16-bit.
    let c6_orig = root.join("case6_gray16_orig.tif");
    let c6_small = root.join("case6_gray16_small.tif");
    let c6_other = root.join("case6_gray16_unrelated.tif");
    let tiff_orig = generate_gray16(800, 600, 606);
    let tiff_small = resize_gray16(&tiff_orig, 400, 300);
    let tiff_other = generate_gray16(800, 600, 699);
    save_tiff_gray16(&c6_orig, &tiff_orig);
    save_tiff_gray16(&c6_small, &tiff_small);
    save_tiff_gray16(&c6_other, &tiff_other);
    expected_groups.push(ExpectedGroup {
        label: "TIFF 16-bit original vs downscaled",
        kind: SuiteMatchKind::Near,
        members: vec![c6_orig.clone(), c6_small],
    });
    must_not_group.push((c6_orig, c6_other, "unrelated TIFF 16-bit images"));

    // Case 7: Photo with EXIF Orientation=6 (stored sideways, displayed upright) vs physically rotated.
    let c7_exif = root.join("case7_exif_orient6.jpg");
    let c7_phys = root.join("case7_phys_rotated.jpg");
    // Displayed upright image is 600x800 (portrait).
    let upright = generate_photo(600, 800, 707);
    save_jpeg(&c7_phys, &upright, 90);
    // Orientation 6 means "rotate 90 CW to display", so stored pixels are rotated 90 CCW (800x600).
    let stored_sideways = rotate90_cw(&rotate90_cw(&rotate90_cw(&upright)));
    let stored_bytes = encode_jpeg_bytes(&stored_sideways, 90);
    let exif_bytes = inject_exif_app1(&stored_bytes, Some(6), Some("OrientCam"), None);
    fs::write(&c7_exif, exif_bytes).unwrap();
    expected_groups.push(ExpectedGroup {
        label: "EXIF Orientation=6 vs physically upright copy",
        kind: SuiteMatchKind::Near,
        members: vec![c7_exif, c7_phys],
    });

    // Case 8: Corrupt file (padded above default min_bytes so walk picks it up).
    let c8_corrupt = root.join("case8_corrupt.jpg");
    let mut bad = vec![0xFF, 0xD8, 0xFF, 0xE0];
    bad.resize(16 * 1024, 0xAB);
    fs::write(&c8_corrupt, bad).unwrap();
    expected_skipped.push(c8_corrupt);

    // Informational near-match pair: same base image with a tiny visual detail changed.
    let rev1 = root.join("info_revision_1.png");
    let rev2 = root.join("info_revision_2.png");
    save_png(&rev1, &generate_sparse_graphic(1200, 900, 808, Some(1)));
    save_png(&rev2, &generate_sparse_graphic(1200, 900, 808, Some(2)));

    AcceptanceSuite {
        dir,
        expected_groups,
        must_not_group,
        expected_skipped,
        revision_pair_info: (rev1, rev2),
    }
}

#[cfg(test)]
mod tests {
    use image::GenericImageView;

    use super::*;

    #[test]
    fn acceptance_suite_generates_valid_expected_assets() {
        let suite = build_acceptance_suite();

        for group in &suite.expected_groups {
            assert!(
                group.members.len() >= 2,
                "group {} needs >= 2 members",
                group.label
            );
            for path in &group.members {
                assert!(path.exists(), "missing expected file {}", path.display());
                let meta = fs::metadata(path).unwrap();
                assert!(
                    meta.len() >= 10 * 1024
                        || path.extension().and_then(|e| e.to_str()) == Some("webp"),
                    "file {} unexpectedly small: {} bytes",
                    path.display(),
                    meta.len()
                );
            }
        }

        // Verify Case 1 dimensions.
        let img1 = image::open(&suite.expected_groups[0].members[0]).unwrap();
        assert_eq!(img1.dimensions(), (2000, 1500));
        let img1_small = image::open(&suite.expected_groups[0].members[1]).unwrap();
        assert_eq!(img1_small.dimensions(), (600, 450));

        // Verify Case 6 TIFF 16-bit files decode with expected dimensions.
        let tiff_orig = image::open(&suite.expected_groups[4].members[0]).unwrap();
        assert_eq!(tiff_orig.dimensions(), (800, 600));

        // Verify Case 7 raw stored orientation vs upright dimensions.
        let exif_stored = image::open(&suite.expected_groups[5].members[0]).unwrap();
        let phys = image::open(&suite.expected_groups[5].members[1]).unwrap();
        assert_eq!(exif_stored.dimensions(), (800, 600));
        assert_eq!(phys.dimensions(), (600, 800));

        // Verify corrupt file exists.
        assert_eq!(suite.expected_skipped.len(), 1);
        assert!(suite.expected_skipped[0].exists());
    }

    #[test]
    fn folder_fingerprint_detects_no_change_and_change() {
        let suite = build_acceptance_suite();
        let fp1 = crate::FolderFingerprint::capture(suite.dir.path()).unwrap();
        let fp2 = crate::FolderFingerprint::capture(suite.dir.path()).unwrap();
        fp1.assert_unchanged(&fp2);

        fs::write(suite.dir.path().join("extra.tmp"), b"changed").unwrap();
        let fp3 = crate::FolderFingerprint::capture(suite.dir.path()).unwrap();
        assert_ne!(fp1, fp3);
    }

    #[test]
    fn huge_sparse_png_streams_header_correctly() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("huge.png");
        // Test streaming writer at moderate size in unit test; M1c bench/test can invoke 11800x11800.
        crate::synth::save_huge_sparse_png(&path, 2048, 2048).unwrap();
        let (w, h) = image::image_dimensions(&path).unwrap();
        assert_eq!((w, h), (2048, 2048));
    }
}
