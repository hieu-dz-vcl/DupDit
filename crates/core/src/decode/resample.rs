//! Streaming area-average resampling to a fixed 256×256 grayscale image.

use thiserror::Error;

const TARGET: usize = 256;
const PIXELS: usize = TARGET * TARGET;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ResampleError {
    #[error("source width and height must both be non-zero")]
    EmptyImage,
    #[error("row width is {actual}, expected {expected}")]
    WrongRowWidth { expected: usize, actual: usize },
    #[error("received more rows than the declared source height")]
    TooManyRows,
    #[error("received {actual} rows, expected {expected}")]
    TooFewRows { expected: usize, actual: usize },
}

/// Incrementally converts grayscale source rows into a 256×256 image.
/// Only the destination accumulator is retained between source rows.
pub struct AreaResizer {
    source_width: usize,
    source_height: usize,
    rows_received: usize,
    accum: Vec<f64>,
}

impl AreaResizer {
    pub fn new(source_width: u32, source_height: u32) -> Result<Self, ResampleError> {
        let source_width = source_width as usize;
        let source_height = source_height as usize;
        if source_width == 0 || source_height == 0 {
            return Err(ResampleError::EmptyImage);
        }

        Ok(Self {
            source_width,
            source_height,
            rows_received: 0,
            accum: vec![0.0; PIXELS],
        })
    }

    /// Adds one 8-bit grayscale source row. The caller may discard it afterward.
    pub fn push_row(&mut self, row: &[u8]) -> Result<(), ResampleError> {
        if self.rows_received >= self.source_height {
            return Err(ResampleError::TooManyRows);
        }
        if row.len() != self.source_width {
            return Err(ResampleError::WrongRowWidth {
                expected: self.source_width,
                actual: row.len(),
            });
        }

        let sy = self.rows_received as f64;
        let dy0 = sy * TARGET as f64 / self.source_height as f64;
        let dy1 = (sy + 1.0) * TARGET as f64 / self.source_height as f64;
        let first_dy = dy0.floor() as usize;
        let end_dy = (dy1.ceil() as usize).min(TARGET);

        let mut horizontal = [0.0f64; TARGET];
        for (dx, value) in horizontal.iter_mut().enumerate() {
            let sx0 = dx as f64 * self.source_width as f64 / TARGET as f64;
            let sx1 = (dx + 1) as f64 * self.source_width as f64 / TARGET as f64;
            let source_start = sx0.floor() as usize;
            let source_end = (sx1.ceil() as usize).min(self.source_width);
            let mut weighted = 0.0;

            for (sx, pixel) in row.iter().enumerate().take(source_end).skip(source_start) {
                let overlap = sx1.min((sx + 1) as f64) - sx0.max(sx as f64);
                if overlap > 0.0 {
                    weighted += *pixel as f64 * overlap;
                }
            }

            *value = weighted / (sx1 - sx0);
        }

        for dy in first_dy..end_dy {
            let overlap = dy1.min((dy + 1) as f64) - dy0.max(dy as f64);
            if overlap <= 0.0 {
                continue;
            }
            let offset = dy * TARGET;
            for (dx, value) in horizontal.iter().enumerate() {
                self.accum[offset + dx] += value * overlap;
            }
        }

        self.rows_received += 1;
        Ok(())
    }

    /// Returns row-major 256×256 grayscale bytes after all source rows arrive.
    pub fn finish(self) -> Result<[u8; PIXELS], ResampleError> {
        if self.rows_received != self.source_height {
            return Err(ResampleError::TooFewRows {
                expected: self.source_height,
                actual: self.rows_received,
            });
        }

        let mut output = [0u8; PIXELS];
        for (dst, value) in output.iter_mut().zip(self.accum) {
            *dst = value.round().clamp(0.0, 255.0) as u8;
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_constant(width: usize, height: usize, value: u8) -> [u8; PIXELS] {
        let mut resizer = AreaResizer::new(width as u32, height as u32).unwrap();
        let row = vec![value; width];
        for _ in 0..height {
            resizer.push_row(&row).unwrap();
        }
        resizer.finish().unwrap()
    }

    #[test]
    fn constant_image_stays_constant_when_upscaled_or_downscaled() {
        for (width, height) in [(1, 1), (200, 400), (512, 512), (4096, 2048)] {
            assert_eq!(feed_constant(width, height, 73), [73; PIXELS]);
        }
    }

    #[test]
    fn two_by_two_blocks_are_area_averaged() {
        let mut resizer = AreaResizer::new(512, 512).unwrap();
        for y in 0..512 {
            let row: Vec<u8> = (0..512)
                .map(|x| if (x + y) % 2 == 0 { 0 } else { 255 })
                .collect();
            resizer.push_row(&row).unwrap();
        }
        let output = resizer.finish().unwrap();
        assert!(output.iter().all(|pixel| *pixel == 128));
    }

    #[test]
    fn identity_size_preserves_pixels() {
        let mut resizer = AreaResizer::new(256, 256).unwrap();
        for y in 0..256 {
            let row: Vec<u8> = (0..256).map(|x| ((x + y) % 256) as u8).collect();
            resizer.push_row(&row).unwrap();
        }
        let output = resizer.finish().unwrap();
        for y in 0..256 {
            for x in 0..256 {
                assert_eq!(output[y * 256 + x], ((x + y) % 256) as u8);
            }
        }
    }

    #[test]
    fn rejects_wrong_row_width_and_row_count() {
        let mut resizer = AreaResizer::new(2, 2).unwrap();
        assert_eq!(
            resizer.push_row(&[1]),
            Err(ResampleError::WrongRowWidth {
                expected: 2,
                actual: 1
            })
        );
        resizer.push_row(&[1, 2]).unwrap();
        assert!(matches!(
            resizer.finish(),
            Err(ResampleError::TooFewRows {
                expected: 2,
                actual: 1
            })
        ));
    }
}
