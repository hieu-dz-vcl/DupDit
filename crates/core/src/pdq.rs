//! PDQ-style 256-bit perceptual hash with an image-quality score.
//!
//! The algorithm follows the published PDQ design (Facebook ThreatExchange,
//! BSD-licensed): Jarosz box-blur and decimation to 64×64, a 2-D DCT-II keeping
//! the 16×16 lowest frequencies, and one bit per coefficient against the median.
//! The quality score is the image-domain gradient metric from the same design.
//!
//! The input is DupDit's normalized 256×256 grayscale image (ADR-004), so no
//! second decode or full-resolution buffer is needed. Hashes are therefore
//! close to, but not bit-identical with, hashes of the original full-size image
//! computed by other PDQ implementations.

use std::sync::OnceLock;

use crate::decode::{GRAY_PIXELS, GRAY_SIDE};

/// Number of bytes in a PDQ hash (256 bits).
pub const PDQ_BYTES: usize = 32;
/// Hamming distance below which two PDQ hashes are treated as near-duplicates
/// by the reference design (`< 32`).
pub const PDQ_NEAR_DUPLICATE_MAX_DIST: u32 = 31;
/// Images whose quality is below this value carry too little gradient
/// information for a reliable fuzzy hash.
pub const PDQ_QUALITY_MIN: u8 = 50;

const WORKING_SIDE: usize = 64;
const DCT_SIDE: usize = 16;

/// A 256-bit PDQ hash and its quality score (0..=100).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pdq {
    pub hash: [u8; PDQ_BYTES],
    pub quality: u8,
}

/// Hamming distance between two PDQ hashes.
pub fn pdq_distance(a: &[u8; PDQ_BYTES], b: &[u8; PDQ_BYTES]) -> u32 {
    a.iter()
        .zip(b)
        .map(|(left, right)| (left ^ right).count_ones())
        .sum()
}

/// Computes the PDQ hash and quality of a normalized grayscale image.
pub fn pdq256(gray256: &[u8; GRAY_PIXELS]) -> Pdq {
    let mut current: Vec<f32> = gray256.iter().map(|value| f32::from(*value)).collect();
    let mut scratch = vec![0f32; GRAY_PIXELS];
    let window = jarosz_window(GRAY_SIDE, WORKING_SIDE);
    for _ in 0..2 {
        for row in 0..GRAY_SIDE {
            box_filter(
                &current[row * GRAY_SIDE..(row + 1) * GRAY_SIDE],
                &mut scratch[row * GRAY_SIDE..(row + 1) * GRAY_SIDE],
                GRAY_SIDE,
                1,
                window,
            );
        }
        for col in 0..GRAY_SIDE {
            box_filter(
                &scratch[col..],
                &mut current[col..],
                GRAY_SIDE,
                GRAY_SIDE,
                window,
            );
        }
    }

    // Decimate to 64×64 by sampling the centre of each cell.
    let mut small = [[0f32; WORKING_SIDE]; WORKING_SIDE];
    for (row, out_row) in small.iter_mut().enumerate() {
        let source_row = ((row as f32 + 0.5) * GRAY_SIDE as f32 / WORKING_SIDE as f32) as usize;
        for (col, value) in out_row.iter_mut().enumerate() {
            let source_col = ((col as f32 + 0.5) * GRAY_SIDE as f32 / WORKING_SIDE as f32) as usize;
            *value = current[source_row * GRAY_SIDE + source_col];
        }
    }

    let quality = gradient_quality(&small);
    let coefficients = dct_low_frequencies(&small);
    Pdq {
        hash: bits_above_median(&coefficients),
        quality,
    }
}

fn jarosz_window(old_dimension: usize, new_dimension: usize) -> usize {
    old_dimension.div_ceil(2 * new_dimension)
}

/// Sliding-window mean with shrinking windows at both ends (reference
/// `box1DFloat`). `stride` lets the same routine run along rows and columns.
fn box_filter(input: &[f32], output: &mut [f32], length: usize, stride: usize, window: usize) {
    let at = |index: usize| index * stride;
    let half = (window + 2) / 2;
    let phase_one = half - 1;
    let phase_two = window - half + 1;

    let (mut left, mut right, mut out) = (0usize, 0usize, 0usize);
    let (mut sum, mut size) = (0f32, 0f32);
    for _ in 0..phase_one {
        sum += input[at(right)];
        size += 1.0;
        right += 1;
    }
    for _ in 0..phase_two {
        sum += input[at(right)];
        size += 1.0;
        output[at(out)] = sum / size;
        right += 1;
        out += 1;
    }
    for _ in (phase_one + phase_two)..length {
        sum += input[at(right)];
        sum -= input[at(left)];
        output[at(out)] = sum / size;
        left += 1;
        right += 1;
        out += 1;
    }
    for _ in 0..phase_one {
        sum -= input[at(left)];
        size -= 1.0;
        output[at(out)] = sum / size;
        left += 1;
        out += 1;
    }
}

/// Image-domain quality metric: scaled sum of absolute neighbour differences.
fn gradient_quality(image: &[[f32; WORKING_SIDE]; WORKING_SIDE]) -> u8 {
    let step = |a: f32, b: f32| (((a - b) * 100.0) / 255.0) as i32;
    let mut sum = 0i32;
    for row in image.iter() {
        for pair in row.windows(2) {
            sum += step(pair[0], pair[1]).abs();
        }
    }
    for rows in image.windows(2) {
        for col in 0..WORKING_SIDE {
            sum += step(rows[0][col], rows[1][col]).abs();
        }
    }
    (sum / 90).min(100) as u8
}

fn dct_matrix() -> &'static [[f32; WORKING_SIDE]; DCT_SIDE] {
    static MATRIX: OnceLock<[[f32; WORKING_SIDE]; DCT_SIDE]> = OnceLock::new();
    MATRIX.get_or_init(|| {
        let scale = (2.0 / WORKING_SIDE as f64).sqrt();
        std::array::from_fn(|frequency| {
            std::array::from_fn(|sample| {
                (scale
                    * (std::f64::consts::PI / (2.0 * WORKING_SIDE as f64)
                        * frequency as f64
                        * (2 * sample + 1) as f64)
                        .cos()) as f32
            })
        })
    })
}

/// 2-D DCT-II of the 64×64 buffer, restricted to the lowest 16×16 frequencies.
fn dct_low_frequencies(image: &[[f32; WORKING_SIDE]; WORKING_SIDE]) -> [[f32; DCT_SIDE]; DCT_SIDE] {
    let matrix = dct_matrix();
    let mut partial = [[0f32; WORKING_SIDE]; DCT_SIDE];
    for (frequency, out_row) in partial.iter_mut().enumerate() {
        for (col, out) in out_row.iter_mut().enumerate() {
            let mut sum = 0f32;
            for (row, image_row) in image.iter().enumerate() {
                sum += matrix[frequency][row] * image_row[col];
            }
            *out = sum;
        }
    }
    let mut result = [[0f32; DCT_SIDE]; DCT_SIDE];
    for (row, out_row) in result.iter_mut().enumerate() {
        for (frequency, out) in out_row.iter_mut().enumerate() {
            let mut sum = 0f32;
            for col in 0..WORKING_SIDE {
                sum += partial[row][col] * matrix[frequency][col];
            }
            *out = sum;
        }
    }
    result
}

fn bits_above_median(coefficients: &[[f32; DCT_SIDE]; DCT_SIDE]) -> [u8; PDQ_BYTES] {
    let mut sorted: Vec<f32> = coefficients.iter().flatten().copied().collect();
    sorted.sort_unstable_by(f32::total_cmp);
    let median = sorted[sorted.len() / 2 - 1];

    let mut hash = [0u8; PDQ_BYTES];
    for (row, values) in coefficients.iter().enumerate() {
        for (col, value) in values.iter().enumerate() {
            if *value > median {
                let bit = row * DCT_SIDE + col;
                hash[bit / 8] |= 1 << (bit % 8);
            }
        }
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(value: u8) -> [u8; GRAY_PIXELS] {
        [value; GRAY_PIXELS]
    }

    fn pattern(seed: usize) -> [u8; GRAY_PIXELS] {
        // Smooth, structured content: a few sinusoids plus a hard-edged rectangle.
        std::array::from_fn(|index| {
            let (x, y) = ((index % GRAY_SIDE) as f32, (index / GRAY_SIDE) as f32);
            let s = seed as f32;
            let mut value = 128.0
                + 70.0
                    * ((x * (0.02 + s * 0.003)) + s).sin()
                    * ((y * (0.03 + s * 0.002)) - s).cos();
            if (40..120).contains(&(x as usize + seed * 7 % 60))
                && (60..140).contains(&(y as usize))
            {
                value += 50.0;
            }
            value.clamp(0.0, 255.0) as u8
        })
    }

    #[test]
    fn flat_images_have_zero_quality() {
        for value in [0u8, 128, 255] {
            assert_eq!(pdq256(&flat(value)).quality, 0);
        }
    }

    #[test]
    fn textured_images_pass_the_quality_gate() {
        assert!(pdq256(&pattern(3)).quality >= PDQ_QUALITY_MIN);
    }

    #[test]
    fn hashing_is_deterministic() {
        assert_eq!(pdq256(&pattern(5)), pdq256(&pattern(5)));
    }

    #[test]
    fn brightness_shift_barely_moves_the_hash() {
        let base = pattern(2);
        let shifted: [u8; GRAY_PIXELS] = std::array::from_fn(|i| base[i].saturating_add(12));
        let distance = pdq_distance(&pdq256(&base).hash, &pdq256(&shifted).hash);
        assert!(distance <= 12, "distance {distance}");
    }

    #[test]
    fn small_noise_stays_below_the_near_duplicate_threshold() {
        let base = pattern(4);
        let noisy: [u8; GRAY_PIXELS] = std::array::from_fn(|i| {
            let jitter = ((i.wrapping_mul(2_654_435_761) >> 13) % 7) as i32 - 3;
            (i32::from(base[i]) + jitter).clamp(0, 255) as u8
        });
        let distance = pdq_distance(&pdq256(&base).hash, &pdq256(&noisy).hash);
        assert!(
            distance <= PDQ_NEAR_DUPLICATE_MAX_DIST,
            "distance {distance}"
        );
    }

    #[test]
    fn unrelated_structures_are_far_apart() {
        let a = pdq256(&pattern(1)).hash;
        let b = pdq256(&pattern(11)).hash;
        assert!(pdq_distance(&a, &b) > 60);
    }

    #[test]
    fn jarosz_window_matches_reference_for_256_to_64() {
        assert_eq!(jarosz_window(256, 64), 2);
    }

    #[test]
    fn box_filter_preserves_constants_and_edges() {
        let input = [5.0f32; 16];
        let mut output = [0f32; 16];
        box_filter(&input, &mut output, 16, 1, 2);
        assert!(output.iter().all(|value| (*value - 5.0).abs() < 1e-5));
    }
}
