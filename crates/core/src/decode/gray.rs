//! Pixel row conversion to 8-bit grayscale (Rec.601, alpha over white).

/// Luma of the single fixed background that transparent pixels are composited
/// over before hashing or SSIM (white). Decoders and tests must agree on it, and
/// it is baked into every cached `gray256`, so changing it requires bumping
/// `HASH_VERSION`. It is a constant rather than a runtime setting on purpose.
pub const ALPHA_BACKGROUND_LUMA: u8 = 255;

// Rec.601 luma weights scaled by 2^16. They sum to exactly 65536.
const LUMA_R: u32 = 19_595;
const LUMA_G: u32 = 38_470;
const LUMA_B: u32 = 7_471;

/// Rec.601 luma of an 8-bit RGB pixel: `0.299 R + 0.587 G + 0.114 B`, rounded.
#[inline]
pub fn luma601(r: u8, g: u8, b: u8) -> u8 {
    ((LUMA_R * u32::from(r) + LUMA_G * u32::from(g) + LUMA_B * u32::from(b) + 32_768) >> 16) as u8
}

/// Composites a gray value with straight alpha over [`ALPHA_BACKGROUND_LUMA`] (white).
#[inline]
pub fn over_white(gray: u8, alpha: u8) -> u8 {
    let a = u32::from(alpha);
    let background = u32::from(ALPHA_BACKGROUND_LUMA);
    ((u32::from(gray) * a + background * (255 - a) + 127) / 255) as u8
}

/// Channel layout of an interleaved 8-bit pixel row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Gray,
    GrayAlpha,
    Rgb,
    Rgba,
}

impl Layout {
    /// Number of interleaved 8-bit channels per pixel.
    pub const fn channels(self) -> usize {
        match self {
            Layout::Gray => 1,
            Layout::GrayAlpha => 2,
            Layout::Rgb => 3,
            Layout::Rgba => 4,
        }
    }
}

/// Converts one interleaved 8-bit row to grayscale.
///
/// `dst` receives one byte per pixel. Alpha, when present, is composited
/// over white after the luma conversion (the two operations commute because
/// both are linear in the color channels).
///
/// # Panics
/// Panics if `src.len() != dst.len() * layout.channels()`.
pub fn row_to_gray(layout: Layout, src: &[u8], dst: &mut [u8]) {
    assert_eq!(
        src.len(),
        dst.len() * layout.channels(),
        "source row does not match destination width"
    );
    match layout {
        Layout::Gray => dst.copy_from_slice(src),
        Layout::GrayAlpha => {
            let (pixels, remainder) = src.as_chunks::<2>();
            debug_assert!(remainder.is_empty());
            for (out, px) in dst.iter_mut().zip(pixels) {
                *out = over_white(px[0], px[1]);
            }
        }
        Layout::Rgb => {
            let (pixels, remainder) = src.as_chunks::<3>();
            debug_assert!(remainder.is_empty());
            for (out, px) in dst.iter_mut().zip(pixels) {
                *out = luma601(px[0], px[1], px[2]);
            }
        }
        Layout::Rgba => {
            let (pixels, remainder) = src.as_chunks::<4>();
            debug_assert!(remainder.is_empty());
            for (out, px) in dst.iter_mut().zip(pixels) {
                *out = over_white(luma601(px[0], px[1], px[2]), px[3]);
            }
        }
    }
}

/// Keeps the high byte of each 16-bit sample (equivalent to `>> 8`).
///
/// # Panics
/// Panics if `src.len() != dst.len()`.
pub fn narrow_row16(src: &[u16], dst: &mut [u8]) {
    assert_eq!(src.len(), dst.len(), "row lengths differ");
    for (out, value) in dst.iter_mut().zip(src) {
        *out = (*value >> 8) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luma_weights_sum_to_one() {
        assert_eq!(LUMA_R + LUMA_G + LUMA_B, 65_536);
        assert_eq!(luma601(255, 255, 255), 255);
        assert_eq!(luma601(0, 0, 0), 0);
        assert_eq!(luma601(200, 200, 200), 200);
    }

    #[test]
    fn luma_matches_floating_point_reference() {
        for (r, g, b) in [(255u8, 0u8, 0u8), (0, 255, 0), (0, 0, 255), (12, 200, 99)] {
            let reference =
                (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)).round();
            let got = f64::from(luma601(r, g, b));
            assert!(
                (got - reference).abs() <= 1.0,
                "{r},{g},{b}: {got} vs {reference}"
            );
        }
    }

    #[test]
    fn alpha_composites_over_white() {
        assert_eq!(over_white(0, 0), ALPHA_BACKGROUND_LUMA);
        assert_eq!(over_white(0, 255), 0);
        assert_eq!(over_white(0, 0), 255);
        assert_eq!(over_white(100, 0), 255);
        assert_eq!(over_white(0, 128), 127);
        assert_eq!(over_white(255, 17), 255);
    }

    #[test]
    fn sixteen_bit_samples_keep_the_high_byte() {
        let mut out = [0u8; 4];
        narrow_row16(&[0x0000, 0x00FF, 0x8000, 0xFFFF], &mut out);
        assert_eq!(out, [0, 0, 0x80, 0xFF]);
    }

    #[test]
    fn rows_convert_for_every_layout() {
        let mut out = [0u8; 2];
        row_to_gray(Layout::Gray, &[7, 9], &mut out);
        assert_eq!(out, [7, 9]);

        row_to_gray(Layout::GrayAlpha, &[0, 255, 0, 0], &mut out);
        assert_eq!(out, [0, 255]);

        row_to_gray(Layout::Rgb, &[255, 255, 255, 0, 0, 0], &mut out);
        assert_eq!(out, [255, 0]);

        row_to_gray(Layout::Rgba, &[0, 0, 0, 255, 0, 0, 0, 0], &mut out);
        assert_eq!(out, [0, 255]);
    }
}
