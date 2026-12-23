//! Perceptual difference hashes derived from the normalized 256×256 grayscale image.

use image::imageops::{self, FilterType};
use image::{GrayImage, Luma};

/// Computes the 64-bit dHash used to find near-duplicate candidates.
///
/// The 256×256 grayscale source is resized to 9×8. Each output bit is set
/// when the pixel on the left is brighter than the pixel on the right.
/// Bits are packed row-major, least-significant bit first.
pub fn dhash64(gray256: &[u8; 256 * 256]) -> u64 {
    let small = resize_gray(gray256, 9, 8);
    let mut hash = 0u64;
    let mut bit = 0;

    for y in 0..8 {
        for x in 0..8 {
            if small.get_pixel(x, y)[0] > small.get_pixel(x + 1, y)[0] {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }

    hash
}

/// Computes the 256-bit dHash used by the stricter near-duplicate verifier.
///
/// The 256×256 grayscale source is resized to 17×16. Bits are packed
/// row-major, least-significant bit first within each byte.
pub fn dhash256(gray256: &[u8; 256 * 256]) -> [u8; 32] {
    let small = resize_gray(gray256, 17, 16);
    let mut hash = [0u8; 32];
    let mut bit = 0usize;

    for y in 0..16 {
        for x in 0..16 {
            if small.get_pixel(x, y)[0] > small.get_pixel(x + 1, y)[0] {
                hash[bit / 8] |= 1 << (bit % 8);
            }
            bit += 1;
        }
    }

    hash
}

fn resize_gray(gray256: &[u8; 256 * 256], width: u32, height: u32) -> GrayImage {
    let source = GrayImage::from_fn(256, 256, |x, y| {
        Luma([gray256[(y * 256 + x) as usize]])
    });
    imageops::resize(&source, width, height, FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horizontal_gradient(reverse: bool) -> [u8; 256 * 256] {
        let mut gray = [0u8; 256 * 256];
        for y in 0..256 {
            for x in 0..256 {
                let value = if reverse { 255 - x as u8 } else { x as u8 };
                gray[y * 256 + x] = value;
            }
        }
        gray
    }

    #[test]
    fn flat_image_has_zero_hashes() {
        let gray = [127u8; 256 * 256];
        assert_eq!(dhash64(&gray), 0);
        assert_eq!(dhash256(&gray), [0; 32]);
    }

    #[test]
    fn increasing_gradient_has_zero_hashes() {
        let gray = horizontal_gradient(false);
        assert_eq!(dhash64(&gray), 0);
        assert_eq!(dhash256(&gray), [0; 32]);
    }

    #[test]
    fn decreasing_gradient_sets_every_hash_bit() {
        let gray = horizontal_gradient(true);
        assert_eq!(dhash64(&gray), u64::MAX);
        assert_eq!(dhash256(&gray), [u8::MAX; 32]);
    }

    #[test]
    fn hashes_are_deterministic() {
        let gray = horizontal_gradient(false);
        assert_eq!(dhash64(&gray), dhash64(&gray));
        assert_eq!(dhash256(&gray), dhash256(&gray));
    }
}
