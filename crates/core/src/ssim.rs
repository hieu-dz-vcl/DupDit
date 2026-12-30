//! Structural Similarity Index (Wang et al. 2004) on 8-bit luma images.
//!
//! Standard parameters: 11×11 Gaussian window with σ = 1.5, K1 = 0.01, K2 = 0.03,
//! dynamic range 255. Only fully covered window positions ("valid" region) are
//! averaged, so there is no border padding. The score is the mean SSIM over the
//! image, in `-1.0..=1.0`.
//!
//! Known weakness (tracked by the hard-negative benchmark, not patched here):
//! images dominated by flat regions score high on a global mean even when small
//! details differ. A local guard (for example a low quantile of the SSIM map)
//! is added only if the benchmark shows it is needed.

use crate::config::MatchingThresholds;
use crate::normalize::{LumaImage, fit_long_side};

/// Side of the square Gaussian window. Images with a shorter side cannot be scored.
pub const SSIM_WINDOW: usize = 11;
const SIGMA: f64 = 1.5;
const DYNAMIC_RANGE: f64 = 255.0;
const K1: f64 = 0.01;
const K2: f64 = 0.03;

fn gaussian_kernel() -> [f64; SSIM_WINDOW] {
    let center = (SSIM_WINDOW / 2) as f64;
    let mut kernel = [0.0; SSIM_WINDOW];
    for (index, weight) in kernel.iter_mut().enumerate() {
        let distance = index as f64 - center;
        *weight = (-(distance * distance) / (2.0 * SIGMA * SIGMA)).exp();
    }
    let total: f64 = kernel.iter().sum();
    kernel.iter_mut().for_each(|weight| *weight /= total);
    kernel
}

/// Separable "valid" convolution with the Gaussian kernel.
fn filter(source: &[f64], width: usize, height: usize, kernel: &[f64; SSIM_WINDOW]) -> Vec<f64> {
    let out_width = width - SSIM_WINDOW + 1;
    let out_height = height - SSIM_WINDOW + 1;

    let mut horizontal = vec![0.0; out_width * height];
    for y in 0..height {
        let row = &source[y * width..(y + 1) * width];
        for x in 0..out_width {
            horizontal[y * out_width + x] = kernel
                .iter()
                .zip(&row[x..x + SSIM_WINDOW])
                .map(|(weight, value)| weight * value)
                .sum();
        }
    }

    let mut output = vec![0.0; out_width * out_height];
    for y in 0..out_height {
        for x in 0..out_width {
            output[y * out_width + x] = kernel
                .iter()
                .enumerate()
                .map(|(offset, weight)| weight * horizontal[(y + offset) * out_width + x])
                .sum();
        }
    }
    output
}

/// Mean SSIM of two equally sized 8-bit luma images.
///
/// Returns `None` when the buffers do not match `width * height` or when either
/// side is shorter than [`SSIM_WINDOW`].
pub fn mean_ssim(a: &[u8], b: &[u8], width: usize, height: usize) -> Option<f64> {
    let expected_len = width.checked_mul(height)?;
    if width < SSIM_WINDOW
        || height < SSIM_WINDOW
        || a.len() != expected_len
        || b.len() != expected_len
    {
        return None;
    }

    let kernel = gaussian_kernel();
    let x: Vec<f64> = a.iter().map(|v| f64::from(*v)).collect();
    let y: Vec<f64> = b.iter().map(|v| f64::from(*v)).collect();
    let xx: Vec<f64> = x.iter().map(|v| v * v).collect();
    let yy: Vec<f64> = y.iter().map(|v| v * v).collect();
    let xy: Vec<f64> = x.iter().zip(&y).map(|(p, q)| p * q).collect();

    let mean_x = filter(&x, width, height, &kernel);
    let mean_y = filter(&y, width, height, &kernel);
    let mean_xx = filter(&xx, width, height, &kernel);
    let mean_yy = filter(&yy, width, height, &kernel);
    let mean_xy = filter(&xy, width, height, &kernel);

    let c1 = (K1 * DYNAMIC_RANGE).powi(2);
    let c2 = (K2 * DYNAMIC_RANGE).powi(2);

    let total: f64 = (0..mean_x.len())
        .map(|i| {
            let (mx, my) = (mean_x[i], mean_y[i]);
            let var_x = (mean_xx[i] - mx * mx).max(0.0);
            let var_y = (mean_yy[i] - my * my).max(0.0);
            let covariance = mean_xy[i] - mx * my;
            ((2.0 * mx * my + c1) * (2.0 * covariance + c2))
                / ((mx * mx + my * my + c1) * (var_x + var_y + c2))
        })
        .sum();
    Some(total / mean_x.len() as f64)
}

/// SSIM between two normalized luma images at a common size.
///
/// The common size keeps the aspect ratio of `reference`; its longest side is the
/// smaller of the two images' longest sides, bounded by
/// `thresholds.ssim_min_dim..=ssim_max_dim`. Both images are resampled to it with
/// the pipeline's single resize filter (a no-op when they already have that size).
/// Returns `None` when the common size is too small for the SSIM window.
pub fn compare_luma(
    reference: &LumaImage,
    other: &LumaImage,
    thresholds: &MatchingThresholds,
) -> Option<f64> {
    let long_side = reference
        .long_side()
        .min(other.long_side())
        .max(thresholds.ssim_min_dim)
        .min(thresholds.ssim_max_dim);
    let (width, height) = fit_long_side(reference.width, reference.height, long_side);
    let reference = reference.resized(width, height);
    let other = other.resized(width, height);
    mean_ssim(
        &reference.pixels,
        &other.pixels,
        width as usize,
        height as usize,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(width: usize, height: usize, seed: u32) -> Vec<u8> {
        let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(12_345);
        // Each seed also changes the smooth structure, not only the noise.
        let (period_x, period_y) = (5.0 + f64::from(seed % 7), 3.0 + f64::from(seed % 5) * 1.3);
        (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (state >> 24) as f64 / 255.0;
                let smooth = ((x as f64 / period_x).sin() + (y as f64 / period_y).cos()) * 40.0;
                (128.0 + smooth + noise * 30.0).clamp(0.0, 255.0) as u8
            })
            .collect()
    }

    #[test]
    fn identical_images_score_one() {
        let image = pattern(64, 48, 1);
        let score = mean_ssim(&image, &image, 64, 48).unwrap();
        assert!((score - 1.0).abs() < 1e-12, "{score}");
    }

    #[test]
    fn score_is_symmetric() {
        let a = pattern(64, 48, 1);
        let b = pattern(64, 48, 2);
        let ab = mean_ssim(&a, &b, 64, 48).unwrap();
        let ba = mean_ssim(&b, &a, 64, 48).unwrap();
        assert!((ab - ba).abs() < 1e-12);
    }

    #[test]
    fn unrelated_and_inverted_images_score_low() {
        let a = pattern(64, 48, 1);
        let unrelated = pattern(64, 48, 4);
        let inverted: Vec<u8> = a.iter().map(|v| 255 - v).collect();
        assert!(mean_ssim(&a, &unrelated, 64, 48).unwrap() < 0.6);
        assert!(mean_ssim(&a, &inverted, 64, 48).unwrap() < 0.0);
    }

    #[test]
    fn mild_distortion_scores_between_unrelated_and_identical() {
        let a = pattern(64, 48, 1);
        let slightly_off: Vec<u8> = a.iter().map(|v| v.saturating_add(3)).collect();
        let noisy: Vec<u8> = a
            .iter()
            .enumerate()
            .map(|(i, v)| v.saturating_add((i % 7) as u8))
            .collect();
        let shifted = mean_ssim(&a, &slightly_off, 64, 48).unwrap();
        let noisier = mean_ssim(&a, &noisy, 64, 48).unwrap();
        assert!(shifted > 0.98, "{shifted}");
        assert!(noisier < shifted && noisier > 0.5, "{noisier}");
    }

    #[test]
    fn matches_a_hand_computed_constant_image_value() {
        // Two flat images: SSIM = (2*mx*my + C1) / (mx^2 + my^2 + C1) everywhere.
        let a = vec![100u8; 20 * 20];
        let b = vec![140u8; 20 * 20];
        let c1 = (0.01f64 * 255.0).powi(2);
        let expected = (2.0 * 100.0 * 140.0 + c1) / (100.0f64.powi(2) + 140.0f64.powi(2) + c1);
        let got = mean_ssim(&a, &b, 20, 20).unwrap();
        assert!((got - expected).abs() < 1e-9, "{got} vs {expected}");
    }

    #[test]
    fn too_small_or_mismatched_inputs_are_rejected() {
        let tiny = vec![0u8; 10 * 40];
        assert_eq!(mean_ssim(&tiny, &tiny, 10, 40), None);
        assert_eq!(mean_ssim(&tiny, &tiny, 40, 10), None);
        let ok = vec![0u8; 20 * 20];
        assert_eq!(mean_ssim(&ok, &ok[..10], 20, 20), None);
    }

    fn luma(width: u32, height: u32, seed: u32) -> LumaImage {
        LumaImage {
            width,
            height,
            pixels: pattern(width as usize, height as usize, seed),
        }
    }

    #[test]
    fn compare_luma_resamples_to_a_common_size_bounded_by_the_thresholds() {
        let thresholds = MatchingThresholds::default();
        let big = luma(256, 192, 3);
        // A same-content image built at a smaller size by area averaging.
        let small = LumaImage {
            width: 128,
            height: 96,
            pixels: crate::normalize::resize_area(&big.pixels, 256, 192, 128, 96),
        };
        let score = compare_luma(&big, &small, &thresholds).unwrap();
        assert!(score > 0.9, "{score}");
        assert_eq!(
            compare_luma(&big, &big, &thresholds),
            Some(score).map(|_| 1.0)
        );
    }

    #[test]
    fn compare_luma_returns_none_when_the_common_size_is_below_the_window() {
        let thresholds = MatchingThresholds {
            ssim_min_dim: 11,
            ..MatchingThresholds::default()
        };
        // 200x6 panorama: common size keeps the 200:6 ratio, its short side < 11.
        let panorama = luma(200, 6, 4);
        assert_eq!(compare_luma(&panorama, &panorama, &thresholds), None);
    }
}
