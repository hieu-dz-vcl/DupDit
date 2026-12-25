//! Full-resolution pixel equality checks for pairs already flagged by perceptual matching.
//!
//! This path is intentionally expensive and budgeted. It is never used for every
//! file in a scan: callers should invoke it only for plausible candidate pairs.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageReader, Rgba, metadata::Orientation};
use thiserror::Error;

use crate::config::MAX_IMAGE_FILE_BYTES;
use crate::decode::{ImageFormat, format::SNIFF_LEN, meta, sniff};

const PIXEL_COMPARE_OVERHEAD_BYTES: u64 = 8 * 1024 * 1024;
const RGBA16_BYTES_PER_PIXEL: u64 = 8;

type Rgba16Image = ImageBuffer<Rgba<u16>, Vec<u16>>;

#[derive(Debug, Error)]
pub enum PixelCompareError {
    #[error("không đọc được ảnh: {0}")]
    Image(#[from] image::ImageError),
    #[error("lỗi I/O khi đọc ảnh: {0}")]
    Io(#[from] std::io::Error),
    #[error("không nhận diện được định dạng ảnh")]
    UnknownFormat,
    #[error("không đủ ngân sách bộ nhớ để so pixel: cần {required} byte, ngân sách {budget} byte")]
    BudgetExceeded { required: u64, budget: u64 },
    #[error("kích thước ảnh vượt giới hạn tính toán")]
    SizeOverflow,
    #[error("bộ giải mã gặp lỗi nội bộ khi so pixel")]
    DecoderPanic,
    #[error("file size {size} bytes exceeds the hard limit of {limit} bytes (200 MiB)")]
    FileTooLarge { size: u64, limit: u64 },
}

#[derive(Debug, Clone, Copy)]
struct ImageInfo {
    width: u32,
    height: u32,
    decoded_bytes: u64,
}

fn detect_format(path: &Path) -> Result<ImageFormat, PixelCompareError> {
    let mut file = File::open(path)?;
    let mut header = [0u8; SNIFF_LEN];
    let mut filled = 0;
    while filled < header.len() {
        match file.read(&mut header[filled..])? {
            0 => break,
            count => filled += count,
        }
    }
    sniff(&header[..filled]).ok_or(PixelCompareError::UnknownFormat)
}

fn inspect(path: &Path) -> Result<ImageInfo, PixelCompareError> {
    let size = fs::metadata(path)?.len();
    if size > MAX_IMAGE_FILE_BYTES {
        return Err(PixelCompareError::FileTooLarge {
            size,
            limit: MAX_IMAGE_FILE_BYTES,
        });
    }
    let format = detect_format(path)?;
    let decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = orientation_for(format, path);
    let (raw_width, raw_height) = decoder.dimensions();
    let (width, height) = if swaps_dimensions(orientation) {
        (raw_height, raw_width)
    } else {
        (raw_width, raw_height)
    };

    Ok(ImageInfo {
        width,
        height,
        decoded_bytes: decoder.total_bytes(),
    })
}

fn orientation_for(format: ImageFormat, path: &Path) -> Orientation {
    let exif = meta::read_for(format, path);
    Orientation::from_exif(exif.orientation).unwrap_or(Orientation::NoTransforms)
}

fn swaps_dimensions(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}

fn decode_rgba16(path: &Path, format: ImageFormat) -> Result<Rgba16Image, PixelCompareError> {
    let decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = orientation_for(format, path);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image.into_rgba16())
}

/// Compares the complete, orientation-normalized decoded pixels of two images.
///
/// The estimated peak includes both retained RGBA16 images, a possible extra
/// full-frame orientation copy, and fixed decoder overhead. If the estimate is
/// above the caller's memory budget, the function returns an error without
/// decoding either full image.
///
/// A panic inside a third-party decoder is reported as
/// [`PixelCompareError::DecoderPanic`] instead of unwinding into grouping.
pub fn compare_full_pixels(
    left: &Path,
    right: &Path,
    memory_budget_bytes: u64,
) -> Result<bool, PixelCompareError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compare_full_pixels_unguarded(left, right, memory_budget_bytes)
    }))
    .unwrap_or(Err(PixelCompareError::DecoderPanic))
}

fn compare_full_pixels_unguarded(
    left: &Path,
    right: &Path,
    memory_budget_bytes: u64,
) -> Result<bool, PixelCompareError> {
    let left_info = inspect(left)?;
    let right_info = inspect(right)?;

    if (left_info.width, left_info.height) != (right_info.width, right_info.height) {
        return Ok(false);
    }

    let pixels = u64::from(left_info.width)
        .checked_mul(u64::from(left_info.height))
        .ok_or(PixelCompareError::SizeOverflow)?;
    let rgba16_bytes = pixels
        .checked_mul(RGBA16_BYTES_PER_PIXEL)
        .ok_or(PixelCompareError::SizeOverflow)?;
    let orientation_copy = left_info
        .decoded_bytes
        .max(right_info.decoded_bytes)
        .checked_mul(2)
        .ok_or(PixelCompareError::SizeOverflow)?;
    let required = rgba16_bytes
        .checked_mul(2)
        .and_then(|bytes| bytes.checked_add(orientation_copy))
        .and_then(|bytes| bytes.checked_add(PIXEL_COMPARE_OVERHEAD_BYTES))
        .ok_or(PixelCompareError::SizeOverflow)?;

    if required > memory_budget_bytes {
        return Err(PixelCompareError::BudgetExceeded {
            required,
            budget: memory_budget_bytes,
        });
    }

    let left_image = decode_rgba16(left, detect_format(left)?)?;
    let right_image = decode_rgba16(right, detect_format(right)?)?;

    if left_image.dimensions() != right_image.dimensions() {
        return Ok(false);
    }

    Ok(left_image.as_raw() == right_image.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use tempfile::tempdir;

    #[test]
    fn pixel_compare_rejects_oversized_file_before_decoder_open() {
        use std::fs::OpenOptions;
        let dir = tempdir().unwrap();
        let oversized = dir.path().join("oversized.png");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&oversized)
            .unwrap()
            .set_len(MAX_IMAGE_FILE_BYTES + 1)
            .unwrap();
        assert!(matches!(
            inspect(&oversized),
            Err(PixelCompareError::FileTooLarge { .. })
        ));
    }

    #[test]
    fn confirms_equal_pixels_across_png_and_tiff() {
        let dir = tempdir().unwrap();
        let png = dir.path().join("source.png");
        let tiff = dir.path().join("copy.tiff");
        let image: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(32, 24, |x, y| {
            Rgb([(x * 7) as u8, (y * 9) as u8, ((x + y) * 3) as u8])
        });
        DynamicImage::ImageRgb8(image).save(&png).unwrap();
        let decoded = image::open(&png).unwrap();
        decoded.save(&tiff).unwrap();

        assert!(compare_full_pixels(&png, &tiff, 16 * 1024 * 1024).unwrap());
    }

    #[test]
    fn rejects_different_pixels() {
        let dir = tempdir().unwrap();
        let left = dir.path().join("left.png");
        let right = dir.path().join("right.png");
        DynamicImage::new_rgb8(8, 8).save(&left).unwrap();
        DynamicImage::new_rgb8(8, 8)
            .brighten(20)
            .save(&right)
            .unwrap();

        assert!(!compare_full_pixels(&left, &right, 16 * 1024 * 1024).unwrap());
    }

    #[test]
    fn checks_budget_before_full_decode() {
        let dir = tempdir().unwrap();
        let left = dir.path().join("left.png");
        let right = dir.path().join("right.png");
        DynamicImage::new_rgb8(8, 8).save(&left).unwrap();
        DynamicImage::new_rgb8(8, 8).save(&right).unwrap();

        assert!(matches!(
            compare_full_pixels(&left, &right, 1),
            Err(PixelCompareError::BudgetExceeded { .. })
        ));
    }
}
