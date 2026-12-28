//! Shared normalization contract for pHash and SSIM (ADR-020).
//!
//! Both fingerprints are derived from the output of [`crate::decode::decode_file`],
//! so they always see the same normalization:
//!
//! | Aspect | Behaviour |
//! |---|---|
//! | EXIF Orientation | applied by the decoder; `width`/`height` are the displayed size |
//! | Alpha | composited over [`ALPHA_BACKGROUND_LUMA`] (white) |
//! | Bit depth | 16-bit samples keep their high byte |
//! | Channels | Rec.601 luma, no mixing of other color modes |
//! | Color space | samples are treated as sRGB (see limitation below) |
//! | Aspect ratio | SSIM luma images keep the source aspect ratio; they are never stretched to a square |
//!
//! **Limitation (TODO):** embedded ICC profiles are ignored. Wide-gamut or
//! CMYK-profiled images are therefore compared on their raw sample values. Adding
//! a color-management dependency is deferred until a benchmark shows it matters.
//!
//! **Resolution:** the decoders reduce every image to a 256×256 matrix (a
//! stretched, area-averaged copy). The aspect-preserving luma image used by SSIM
//! is rebuilt from that matrix and the displayed size, so it can be at most
//! [`NORMALIZED_SOURCE_SIDE`] pixels on its longest side. Larger SSIM sizes
//! would need the decoders to emit larger matrices.

use std::borrow::Cow;

use crate::decode::{Decoded, GRAY_PIXELS, GRAY_SIDE};

pub use crate::decode::gray::ALPHA_BACKGROUND_LUMA;

/// Longest side of the grayscale matrix the decoders provide.
pub const NORMALIZED_SOURCE_SIDE: u32 = GRAY_SIDE as u32;

/// An 8-bit luma image stored row-major.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LumaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl LumaImage {
    /// Longest side in pixels.
    pub fn long_side(&self) -> u32 {
        self.width.max(self.height)
    }

    /// Heap bytes held by the pixel buffer.
    pub fn byte_len(&self) -> usize {
        self.pixels.len()
    }

    /// Returns this image resampled to `width`×`height`, borrowing when the size already matches.
    pub fn resized(&self, width: u32, height: u32) -> Cow<'_, LumaImage> {
        if (self.width, self.height) == (width, height) {
            return Cow::Borrowed(self);
        }
        Cow::Owned(LumaImage {
            width,
            height,
            pixels: resize_area(
                &self.pixels,
                self.width as usize,
                self.height as usize,
                width as usize,
                height as usize,
            ),
        })
    }
}

/// Size with the source aspect ratio whose longest side is `long_side`.
///
/// The shorter side is rounded to the nearest pixel and is at least 1.
pub fn fit_long_side(width: u32, height: u32, long_side: u32) -> (u32, u32) {
    let (width, height) = (width.max(1), height.max(1));
    let source_long = u64::from(width.max(height));
    let scaled = |side: u32| -> u32 {
        let value = (u64::from(side) * u64::from(long_side) + source_long / 2) / source_long;
        u32::try_from(value).unwrap_or(u32::MAX).max(1)
    };
    if width >= height {
        (long_side.max(1), scaled(height))
    } else {
        (scaled(width), long_side.max(1))
    }
}

/// True when the two displayed sizes have aspect ratios within `max_diff`
/// (relative to the first, the reference image).
pub fn aspect_ratio_within(reference: (u32, u32), other: (u32, u32), max_diff: f64) -> bool {
    let lhs = u64::from(reference.0) * u64::from(other.1);
    let rhs = u64::from(other.0) * u64::from(reference.1);
    if lhs == 0 {
        return false;
    }
    lhs.abs_diff(rhs) as f64 <= max_diff.max(0.0) * lhs as f64
}

/// Builds the aspect-preserving luma image used for SSIM from a decoded image.
///
/// The longest side is `min(source long side, max_dim, 256)`; images are never enlarged.
pub fn luma_thumbnail(decoded: &Decoded, max_dim: u32) -> LumaImage {
    let source_long = decoded.width.max(decoded.height).max(1);
    let long_side = source_long.min(max_dim).clamp(1, NORMALIZED_SOURCE_SIDE);
    let (width, height) = fit_long_side(decoded.width, decoded.height, long_side);
    let pixels = resize_area(
        decoded.gray256.as_slice(),
        GRAY_SIDE,
        GRAY_SIDE,
        width as usize,
        height as usize,
    );
    debug_assert_eq!(pixels.len(), (width * height) as usize);
    LumaImage {
        width,
        height,
        pixels,
    }
}

/// Per-axis box weights: destination cell `i` averages the source interval it
/// covers, with fractional edge overlap. Enlarging degenerates to replication.
fn axis_spans(source: usize, destination: usize) -> Vec<(usize, Vec<f64>)> {
    let scale = source as f64 / destination as f64;
    (0..destination)
        .map(|index| {
            let low = index as f64 * scale;
            let high = (index + 1) as f64 * scale;
            let first = (low.floor() as usize).min(source - 1);
            let end = (high.ceil() as usize).clamp(first + 1, source);
            let mut weights: Vec<f64> = (first..end)
                .map(|cell| (high.min((cell + 1) as f64) - low.max(cell as f64)).max(0.0))
                .collect();
            let total: f64 = weights.iter().sum();
            if total > 0.0 {
                weights.iter_mut().for_each(|weight| *weight /= total);
            } else {
                weights = vec![1.0];
            }
            (first, weights)
        })
        .collect()
}

/// The single fixed resize filter of the pipeline: separable area (box) averaging.
///
/// Deterministic, with no ringing, and exact for constant images.
///
/// # Panics
/// Panics if a dimension is zero or `src.len() != src_width * src_height`.
pub fn resize_area(
    src: &[u8],
    src_width: usize,
    src_height: usize,
    dst_width: usize,
    dst_height: usize,
) -> Vec<u8> {
    assert!(src_width > 0 && src_height > 0 && dst_width > 0 && dst_height > 0);
    assert_eq!(src.len(), src_width * src_height, "source length mismatch");
    if (src_width, src_height) == (dst_width, dst_height) {
        return src.to_vec();
    }

    let columns = axis_spans(src_width, dst_width);
    let rows = axis_spans(src_height, dst_height);

    let mut horizontal = vec![0.0f64; dst_width * src_height];
    for (y, source_row) in src.chunks_exact(src_width).enumerate() {
        for (x, (first, weights)) in columns.iter().enumerate() {
            horizontal[y * dst_width + x] = weights
                .iter()
                .enumerate()
                .map(|(offset, weight)| weight * f64::from(source_row[first + offset]))
                .sum();
        }
    }

    let mut output = vec![0u8; dst_width * dst_height];
    for (y, (first, weights)) in rows.iter().enumerate() {
        for x in 0..dst_width {
            let value: f64 = weights
                .iter()
                .enumerate()
                .map(|(offset, weight)| weight * horizontal[(first + offset) * dst_width + x])
                .sum();
            output[y * dst_width + x] = value.round().clamp(0.0, 255.0) as u8;
        }
    }
    output
}

// Keeps the 256-wide assumption in `luma_thumbnail` honest if the decoder contract changes.
const _: () = assert!(GRAY_PIXELS == GRAY_SIDE * GRAY_SIDE);

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(width: u32, height: u32, fill: impl Fn(usize, usize) -> u8) -> Decoded {
        let mut gray = Box::new([0u8; GRAY_PIXELS]);
        for y in 0..GRAY_SIDE {
            for x in 0..GRAY_SIDE {
                gray[y * GRAY_SIDE + x] = fill(x, y);
            }
        }
        Decoded {
            width,
            height,
            orientation: 1,
            has_exif: false,
            gray256: gray,
        }
    }

    #[test]
    fn fit_long_side_keeps_aspect_ratio_and_rounds() {
        assert_eq!(fit_long_side(4000, 3000, 256), (256, 192));
        assert_eq!(fit_long_side(3000, 4000, 256), (192, 256));
        assert_eq!(fit_long_side(100, 100, 64), (64, 64));
        // Extreme panorama never collapses to zero rows.
        assert_eq!(fit_long_side(10_000, 3, 256), (256, 1));
        assert_eq!(fit_long_side(1, 1, 1), (1, 1));
    }

    #[test]
    fn aspect_ratio_gate_uses_relative_tolerance() {
        assert!(aspect_ratio_within((4000, 3000), (800, 600), 0.0));
        // Typical resize rounding error stays inside 2%.
        assert!(aspect_ratio_within((4000, 3000), (801, 600), 0.02));
        assert!(!aspect_ratio_within((4000, 3000), (700, 700), 0.02));
        assert!(!aspect_ratio_within((0, 10), (10, 10), 0.5));
        // Landscape vs portrait of the same shape is a different aspect ratio.
        assert!(!aspect_ratio_within((4000, 3000), (3000, 4000), 0.02));
    }

    #[test]
    fn resize_is_exact_for_constant_images_and_identity() {
        let flat = vec![73u8; 37 * 19];
        for (w, h) in [(5, 5), (37, 19), (100, 60), (1, 1)] {
            assert!(resize_area(&flat, 37, 19, w, h).iter().all(|v| *v == 73));
        }
        let ramp: Vec<u8> = (0..64).map(|v| v as u8).collect();
        assert_eq!(resize_area(&ramp, 8, 8, 8, 8), ramp);
    }

    #[test]
    fn resize_averages_areas() {
        // 4x2 checker-like rows downscaled by two on both axes -> exact block means.
        let src = [0u8, 100, 200, 40, 100, 200, 40, 0];
        let out = resize_area(&src, 4, 2, 2, 1);
        assert_eq!(out, vec![100, 70]); // (0+100+100+200)/4, (200+40+40+0)/4
    }

    #[test]
    fn thumbnail_keeps_displayed_aspect_ratio_and_never_enlarges() {
        let wide = luma_thumbnail(&decoded(4000, 3000, |_, _| 90), 256);
        assert_eq!((wide.width, wide.height), (256, 192));

        let tall = luma_thumbnail(&decoded(3000, 4000, |_, _| 90), 256);
        assert_eq!((tall.width, tall.height), (192, 256));

        // A 200x150 source is not enlarged to 256.
        let small = luma_thumbnail(&decoded(200, 150, |_, _| 90), 256);
        assert_eq!((small.width, small.height), (200, 150));

        // Requests above the 256 source are capped.
        let capped = luma_thumbnail(&decoded(4000, 3000, |_, _| 90), 1024);
        assert_eq!(capped.long_side(), NORMALIZED_SOURCE_SIDE);

        let bounded = luma_thumbnail(&decoded(4000, 3000, |_, _| 90), 128);
        assert_eq!((bounded.width, bounded.height), (128, 96));
    }

    #[test]
    fn thumbnail_of_a_stretched_gradient_recovers_a_horizontal_gradient() {
        let thumb = luma_thumbnail(&decoded(4000, 3000, |x, _| x as u8), 256);
        for row in thumb.pixels.chunks_exact(thumb.width as usize) {
            assert_eq!(row[0], 0);
            assert_eq!(row[255], 255);
        }
    }

    #[test]
    fn resized_borrows_when_the_size_matches() {
        let image = LumaImage {
            width: 4,
            height: 4,
            pixels: vec![1; 16],
        };
        assert!(matches!(image.resized(4, 4), Cow::Borrowed(_)));
        let smaller = image.resized(2, 2);
        assert_eq!((smaller.width, smaller.height), (2, 2));
    }
}
