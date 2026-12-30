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
    let source = GrayImage::from_fn(256, 256, |x, y| Luma([gray256[(y * 256 + x) as usize]]));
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

/// Computes a 64-bit DCT perceptual hash from the normalized 256×256 grayscale image.
///
/// This is an additional fingerprint channel for experiments; it does not replace
/// dHash64 and is not yet used as an acceptance rule by the matcher.
/// The low-frequency 8×8 DCT coefficients are thresholded by their median.
pub fn phash64(gray256: &[u8; 256 * 256]) -> u64 {
    use std::sync::OnceLock;

    const N: usize = 32;
    const LOW: usize = 8;
    static BASIS: OnceLock<[[f64; N]; LOW]> = OnceLock::new();

    let basis = BASIS.get_or_init(|| {
        std::array::from_fn(|frequency| {
            std::array::from_fn(|sample| {
                let scale = if frequency == 0 {
                    (1.0 / N as f64).sqrt()
                } else {
                    (2.0 / N as f64).sqrt()
                };
                scale
                    * (((std::f64::consts::PI * (2 * sample + 1) as f64 * frequency as f64)
                        / (2.0 * N as f64))
                        .cos())
            })
        })
    });

    let small = resize_gray(gray256, N as u32, N as u32);
    let mut rows = [[0.0f64; N]; LOW];

    // First DCT pass: transform rows and retain only the low eight frequencies.
    for (frequency, frequency_row) in rows.iter_mut().enumerate() {
        for (y, output) in frequency_row.iter_mut().enumerate() {
            let mut sum = 0.0;
            for (x, coefficient) in basis[frequency].iter().enumerate() {
                sum += f64::from(small.get_pixel(x as u32, y as u32)[0]) * coefficient;
            }
            *output = sum;
        }
    }

    // Second DCT pass: transform columns; exclude DC from the median and hash.
    let mut coefficients = [0.0f64; LOW * LOW];
    for fy in 0..LOW {
        for fx in 0..LOW {
            let mut sum = 0.0;
            for y in 0..N {
                sum += rows[fx][y] * basis[fy][y];
            }
            coefficients[fy * LOW + fx] = sum;
        }
    }

    let mut median_values = coefficients[1..].to_vec();
    median_values.sort_unstable_by(f64::total_cmp);
    let median = median_values[median_values.len() / 2];

    coefficients
        .iter()
        .enumerate()
        .fold(0u64, |hash, (index, value)| {
            if index != 0 && *value >= median {
                hash | (1u64 << (63 - index))
            } else {
                hash
            }
        })
}

#[cfg(test)]
mod phash_tests {
    use super::*;

    #[test]
    fn phash_is_deterministic() {
        let gray = std::array::from_fn(|i| ((i * 13 + i / 256) % 256) as u8);
        assert_eq!(phash64(&gray), phash64(&gray));
    }

    #[test]
    fn phash_is_invariant_to_uniform_brightness_offset_without_clipping() {
        let base = std::array::from_fn(|i| 40 + ((i * 7 + i / 256) % 120) as u8);
        let shifted = std::array::from_fn(|i| base[i] + 30);
        assert_eq!(phash64(&base), phash64(&shifted));
    }

    #[test]
    fn phash_changes_for_structurally_different_images() {
        let horizontal = std::array::from_fn(|i| (i % 256) as u8);
        let vertical = std::array::from_fn(|i| (i / 256) as u8);
        assert_ne!(phash64(&horizontal), phash64(&vertical));
    }
}
