//! Full-frame decoding through the `image` crate (JPEG, WebP, BMP).
//!
//! These decoders cannot stream rows, so the whole frame is reserved from the
//! [`MemoryBudget`] before it is allocated. A frame larger than the budget runs
//! exclusively instead of being rejected.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageError, ImageReader};

use super::chroma::ChromaAccumulator;
use super::gray::{Layout, narrow_row16, row_to_gray};
use super::{
    AreaResizer, DecodeError, FIXED_OVERHEAD_BYTES, ImageFormat, MAX_BUFFER_BYTES, MemoryBudget,
    Raw, too_large,
};

/// Extra bytes, as a percentage of the frame, that the third-party decoders
/// may hold at the same time as the output frame (planes, scratch rows).
const SCRATCH_PERCENT: u64 = 100;

pub(super) fn decode(
    path: &Path,
    format: ImageFormat,
    budget: &MemoryBudget,
) -> Result<Raw, DecodeError> {
    let image_format = match format {
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::Webp => image::ImageFormat::WebP,
        ImageFormat::Bmp => image::ImageFormat::Bmp,
        other => {
            return Err(DecodeError::Unsupported(format!(
                "{} không đi qua đường giải mã toàn khung",
                other.name()
            )));
        }
    };

    let mut reader = ImageReader::with_format(BufReader::new(File::open(path)?), image_format);
    let mut limits = image::Limits::no_limits();
    limits.max_alloc = Some(MAX_BUFFER_BYTES);
    reader.limits(limits);

    let decoder = reader.into_decoder().map_err(image_error)?;
    let (width, height) = decoder.dimensions();
    let frame = decoder.total_bytes();
    if frame > MAX_BUFFER_BYTES {
        return Err(too_large(format.name()));
    }

    let _permit = budget.acquire(FIXED_OVERHEAD_BYTES + frame + frame * SCRATCH_PERCENT / 100);
    let decoded = DynamicImage::from_decoder(decoder).map_err(image_error)?;

    let mut resizer = AreaResizer::new(width, height)?;
    let mut chroma = super::chroma::ChromaAccumulator::new(width, height);
    feed(&decoded, &mut resizer, &mut chroma)?;
    Ok(Raw::from_resizer(resizer, width, height)?.with_chroma(chroma))
}

fn feed(
    image: &DynamicImage,
    resizer: &mut AreaResizer,
    chroma: &mut ChromaAccumulator,
) -> Result<(), DecodeError> {
    let width = image.width() as usize;
    match image {
        DynamicImage::ImageLuma8(b) => feed8(b.as_raw(), width, Layout::Gray, resizer, chroma),
        DynamicImage::ImageLumaA8(b) => {
            feed8(b.as_raw(), width, Layout::GrayAlpha, resizer, chroma)
        }
        DynamicImage::ImageRgb8(b) => feed8(b.as_raw(), width, Layout::Rgb, resizer, chroma),
        DynamicImage::ImageRgba8(b) => feed8(b.as_raw(), width, Layout::Rgba, resizer, chroma),
        DynamicImage::ImageLuma16(b) => feed16(b.as_raw(), width, Layout::Gray, resizer, chroma),
        DynamicImage::ImageLumaA16(b) => {
            feed16(b.as_raw(), width, Layout::GrayAlpha, resizer, chroma)
        }
        DynamicImage::ImageRgb16(b) => feed16(b.as_raw(), width, Layout::Rgb, resizer, chroma),
        DynamicImage::ImageRgba16(b) => feed16(b.as_raw(), width, Layout::Rgba, resizer, chroma),
        // Floating-point and any future variants: let `image` convert.
        other => feed8(
            other.to_rgba8().as_raw(),
            width,
            Layout::Rgba,
            resizer,
            chroma,
        ),
    }
}

fn feed8(
    raw: &[u8],
    width: usize,
    layout: Layout,
    resizer: &mut AreaResizer,
    chroma: &mut ChromaAccumulator,
) -> Result<(), DecodeError> {
    let mut gray = vec![0u8; width];
    for row in raw.chunks_exact(width * layout.channels()) {
        chroma.push_row(layout, row);
        row_to_gray(layout, row, &mut gray);
        resizer.push_row(&gray)?;
    }
    Ok(())
}

fn feed16(
    raw: &[u16],
    width: usize,
    layout: Layout,
    resizer: &mut AreaResizer,
    chroma: &mut ChromaAccumulator,
) -> Result<(), DecodeError> {
    let stride = width * layout.channels();
    let mut narrow = vec![0u8; stride];
    let mut gray = vec![0u8; width];
    for row in raw.chunks_exact(stride) {
        narrow_row16(row, &mut narrow);
        chroma.push_row(layout, &narrow);
        row_to_gray(layout, &narrow, &mut gray);
        resizer.push_row(&gray)?;
    }
    Ok(())
}

fn image_error(error: ImageError) -> DecodeError {
    match error {
        ImageError::IoError(io) => DecodeError::Io(io),
        ImageError::Unsupported(e) => DecodeError::Unsupported(e.to_string()),
        other => DecodeError::Corrupt(other.to_string()),
    }
}
