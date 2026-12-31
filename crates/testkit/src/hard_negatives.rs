//! Deterministic synthetic hard-negative fixtures for the pHash + SSIM tests.
//!
//! These fixtures exercise the matching mechanism only. They are not a labelled
//! real-world corpus and must not be used to select production thresholds.

use std::path::PathBuf;

use image::{Rgb, RgbImage, imageops};
use tempfile::TempDir;

use crate::synth::{generate_sparse_graphic, resize_rgb, save_jpeg, save_png};

/// Why a pair is included in the synthetic matching suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardNegativeKind {
    /// Same source image after an in-scope resize/recompression.
    InScopePositiveVariant,
    /// Different image content with a deliberately shared composition and palette.
    InScopeDifferentContent,
    /// Crop, watermark/text-like overlay, or deliberate color edit; outside ADR-020.
    OutOfScopeTransformation,
}

/// A labelled pair of synthetic images. Labels describe fixture construction,
/// not a measured classification result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardNegativePair {
    pub label: &'static str,
    pub kind: HardNegativeKind,
    pub left: PathBuf,
    pub right: PathBuf,
}

/// Temporary image corpus used by matching hard-negative integration tests.
pub struct HardNegativeSuite {
    pub dir: TempDir,
    pub pairs: Vec<HardNegativePair>,
}

/// Builds deterministic positive variants and negatives sharing layouts,
/// palettes, textures, or visual structure.
pub fn build_hard_negative_suite() -> HardNegativeSuite {
    let dir = tempfile::tempdir().expect("failed to create hard-negative fixture directory");
    let root = dir.path();
    let themes = [
        ("cool", [232, 239, 244], [28, 77, 112]),
        ("warm", [246, 229, 207], [132, 65, 35]),
        ("green", [226, 239, 218], [45, 92, 53]),
        ("violet", [235, 226, 244], [83, 54, 112]),
        ("mono", [245, 245, 245], [24, 24, 24]),
        ("gold", [247, 232, 190], [112, 75, 22]),
    ];
    let mut pairs = Vec::new();

    let source = themed_graphic(640, 480, 9_000, themes[0].1, themes[0].2);
    let original = root.join("positive-source.png");
    save_png(&original, &source);
    let resized = root.join("positive-resized-recompressed.jpg");
    save_jpeg(&resized, &resize_rgb(&source, 320, 240), 72);
    pairs.push(HardNegativePair {
        label: "same source, resized and JPEG recompressed",
        kind: HardNegativeKind::InScopePositiveVariant,
        left: original.clone(),
        right: resized,
    });
    let recompressed = root.join("positive-recompressed.jpg");
    save_jpeg(&recompressed, &source, 48);
    pairs.push(HardNegativePair {
        label: "same dimensions, JPEG recompressed at lower quality",
        kind: HardNegativeKind::InScopePositiveVariant,
        left: original.clone(),
        right: recompressed,
    });

    for (index, (theme, light, dark)) in themes.into_iter().enumerate() {
        let left = root.join(format!("{theme}-layout-a.png"));
        let right = root.join(format!("{theme}-layout-b.png"));
        let first = themed_graphic(640, 480, 10_000 + index as u64 * 2, light, dark);
        let second = themed_graphic(640, 480, 10_001 + index as u64 * 2, light, dark);
        save_png(&left, &first);
        save_png(&right, &second);
        pairs.push(HardNegativePair {
            label: "different interior content, shared composition/palette/texture",
            kind: HardNegativeKind::InScopeDifferentContent,
            left,
            right,
        });
    }

    let cropped = root.join("out-of-scope-crop.png");
    let crop = imageops::crop_imm(&source, 48, 32, 544, 416).to_image();
    save_png(
        &cropped,
        &imageops::resize(&crop, 640, 480, imageops::FilterType::Triangle),
    );
    pairs.push(HardNegativePair {
        label: "cropped version (outside ADR-020)",
        kind: HardNegativeKind::OutOfScopeTransformation,
        left: original.clone(),
        right: cropped,
    });

    let watermarked = root.join("out-of-scope-watermark.png");
    let mut overlay = source.clone();
    for y in 190..250 {
        for x in 150..490 {
            if (x + y) % 9 < 5 {
                overlay.put_pixel(x, y, Rgb([250, 30, 30]));
            }
        }
    }
    save_png(&watermarked, &overlay);
    pairs.push(HardNegativePair {
        label: "large watermark/text-like overlay (outside ADR-020)",
        kind: HardNegativeKind::OutOfScopeTransformation,
        left: original.clone(),
        right: watermarked,
    });

    let recolored = root.join("out-of-scope-color-edit.png");
    let mut color_edit = source;
    for pixel in color_edit.pixels_mut() {
        pixel.0 = [pixel[2], pixel[0], pixel[1]];
    }
    save_png(&recolored, &color_edit);
    pairs.push(HardNegativePair {
        label: "deliberate color edit (outside ADR-020)",
        kind: HardNegativeKind::OutOfScopeTransformation,
        left: original,
        right: recolored,
    });

    HardNegativeSuite { dir, pairs }
}

fn themed_graphic(width: u32, height: u32, seed: u64, light: [u8; 3], dark: [u8; 3]) -> RgbImage {
    let source = generate_sparse_graphic(width, height, seed, None);
    let mut output = RgbImage::new(width, height);
    for (x, y, pixel) in output.enumerate_pixels_mut() {
        let value = source.get_pixel(x, y)[0];
        let amount = f32::from(value) / 255.0;
        let channel = |index: usize| {
            (f32::from(dark[index]) * (1.0 - amount) + f32::from(light[index]) * amount).round()
                as u8
        };
        *pixel = Rgb([channel(0), channel(1), channel(2)]);
    }
    output
}
