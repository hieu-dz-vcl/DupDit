//! 64-bit DCT perceptual hash (pHash) of the normalized grayscale matrix.
//!
//! The algorithm is the widely used one (as in the `imagehash` library):
//!
//! 1. Reduce the 256×256 matrix to 32×32 by averaging 8×8 blocks.
//! 2. Take the 2-D DCT-II and keep the 8×8 block of lowest frequencies.
//! 3. Set a bit for every coefficient strictly greater than the median of those 64
//!    values (the DC term takes part in the median, as in `imagehash`).
//!
//! Bit `u * 8 + v` (least-significant first) belongs to vertical frequency `u` and
//! horizontal frequency `v`.
//!
//! pHash is only a candidate filter. It never decides that two images are
//! versions of the same image: every pair must still pass SSIM (ADR-020).

use std::sync::OnceLock;

use crate::decode::{GRAY_PIXELS, GRAY_SIDE};

const HASH_SIDE: usize = 32;
const LOW_FREQUENCIES: usize = 8;
const BLOCK: usize = GRAY_SIDE / HASH_SIDE;
/// Coefficients are rounded to this grid before the median comparison so that
/// floating-point noise (for example in flat images) cannot flip bits across platforms.
const QUANTUM: f64 = 1e6;

type CosineTable = [[f64; HASH_SIDE]; LOW_FREQUENCIES];

fn cosine_table() -> &'static CosineTable {
    static TABLE: OnceLock<CosineTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [[0.0; HASH_SIDE]; LOW_FREQUENCIES];
        for (frequency, row) in table.iter_mut().enumerate() {
            for (position, value) in row.iter_mut().enumerate() {
                *value = (((2 * position + 1) * frequency) as f64 * std::f64::consts::PI
                    / (2 * HASH_SIDE) as f64)
                    .cos();
            }
        }
        table
    })
}

/// Computes the pHash of a 256×256 grayscale matrix.
pub fn phash64(gray256: &[u8; GRAY_PIXELS]) -> u64 {
    let mut small = [[0.0f64; HASH_SIDE]; HASH_SIDE];
    for (block_y, small_row) in small.iter_mut().enumerate() {
        for (block_x, cell) in small_row.iter_mut().enumerate() {
            let mut sum = 0u32;
            for dy in 0..BLOCK {
                let row = (block_y * BLOCK + dy) * GRAY_SIDE + block_x * BLOCK;
                sum += gray256[row..row + BLOCK]
                    .iter()
                    .map(|v| u32::from(*v))
                    .sum::<u32>();
            }
            *cell = f64::from(sum) / (BLOCK * BLOCK) as f64;
        }
    }

    let cosine = cosine_table();
    // Horizontal pass: only the low horizontal frequencies are needed.
    let mut rows = [[0.0f64; LOW_FREQUENCIES]; HASH_SIDE];
    for (y, row) in rows.iter_mut().enumerate() {
        for (v, out) in row.iter_mut().enumerate() {
            *out = (0..HASH_SIDE).map(|x| cosine[v][x] * small[y][x]).sum();
        }
    }
    let mut coefficients = [0i64; LOW_FREQUENCIES * LOW_FREQUENCIES];
    for u in 0..LOW_FREQUENCIES {
        for v in 0..LOW_FREQUENCIES {
            let value: f64 = (0..HASH_SIDE).map(|y| cosine[u][y] * rows[y][v]).sum();
            coefficients[u * LOW_FREQUENCIES + v] = (value * QUANTUM).round() as i64;
        }
    }

    let mut sorted = coefficients;
    sorted.sort_unstable();
    // Median of 64 values is the mean of the two middle ones; compare 2*c to avoid fractions.
    let doubled_median = sorted[31] + sorted[32];

    coefficients
        .iter()
        .enumerate()
        .fold(0u64, |hash, (bit, value)| {
            if 2 * *value > doubled_median {
                hash | (1u64 << bit)
            } else {
                hash
            }
        })
}

/// Hamming distance between two 64-bit hashes.
#[inline]
pub fn hamming64(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix(fill: impl Fn(usize, usize) -> u8) -> Box<[u8; GRAY_PIXELS]> {
        let mut m = Box::new([0u8; GRAY_PIXELS]);
        for y in 0..GRAY_SIDE {
            for x in 0..GRAY_SIDE {
                m[y * GRAY_SIDE + x] = fill(x, y);
            }
        }
        m
    }

    fn structured(x: usize, y: usize) -> u8 {
        let fx = x as f64 / 256.0;
        let fy = y as f64 / 256.0;
        let wave = (fx * 9.0).sin() * (fy * 5.0).cos() * 60.0;
        let blob = if (fx - 0.3).powi(2) + (fy - 0.6).powi(2) < 0.04 {
            70.0
        } else {
            0.0
        };
        (110.0 + wave + blob + fx * 40.0).clamp(0.0, 255.0) as u8
    }

    #[test]
    fn flat_images_hash_to_the_same_dc_only_value_on_any_brightness() {
        let dark = phash64(&matrix(|_, _| 10));
        let bright = phash64(&matrix(|_, _| 240));
        assert_eq!(dark, 1, "only the DC bit exceeds the median");
        assert_eq!(dark, bright);
    }

    #[test]
    fn hash_is_deterministic_and_has_roughly_balanced_bits() {
        let m = matrix(structured);
        let first = phash64(&m);
        assert_eq!(first, phash64(&m));
        let ones = first.count_ones();
        assert!((20..=44).contains(&ones), "unbalanced hash: {ones} ones");
    }

    #[test]
    fn brightness_and_mild_contrast_changes_move_few_bits() {
        let base = phash64(&matrix(structured));
        let brighter = phash64(&matrix(|x, y| structured(x, y).saturating_add(15)));
        let lower_contrast = phash64(&matrix(|x, y| {
            (128.0 + (f64::from(structured(x, y)) - 128.0) * 0.8) as u8
        }));
        assert!(hamming64(base, brighter) <= 6);
        assert!(hamming64(base, lower_contrast) <= 6);
    }

    #[test]
    fn different_structure_gives_a_distant_hash() {
        let a = phash64(&matrix(structured));
        let b = phash64(&matrix(|x, y| {
            structured(255 - x, y).wrapping_add((y / 8) as u8)
        }));
        assert!(hamming64(a, b) > 10, "distance {}", hamming64(a, b));
    }

    #[test]
    fn hamming_distance_counts_differing_bits() {
        assert_eq!(hamming64(0, 0), 0);
        assert_eq!(hamming64(0b1011, 0b0001), 2);
        assert_eq!(hamming64(u64::MAX, 0), 64);
    }
}
