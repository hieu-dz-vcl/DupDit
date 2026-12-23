//! Image decoding and normalization.
//!
//! Every supported file is reduced to a 256×256 grayscale matrix (ADR-004) plus
//! the metadata the matcher needs. Decoders stream rows into AreaResizer
//! wherever the format allows, so peak memory does not grow with image size.
//!
//! | Format | Strategy |
//! |---|---|
//! | JPEG | reduced-IDCT (1/2, 1/4 or 1/8) before area resampling |
//! | PNG | row by row (interlaced PNG falls back to a budgeted full frame) |
//! | TIFF | one strip, or one row of tiles, at a time |
//! | WebP, BMP | full decode through the image crate, reserved from the budget |

pub mod format;
pub mod gray;
mod jpeg;
pub mod memory;
pub mod meta;
pub mod orient;
mod png_stream;
mod raster;
pub mod resample;
mod tiff_stream;

use std::fs::File;
use std::io::Read;
use std::path::Path;

use thiserror::Error;

pub use format::{ImageFormat, sniff};
pub use memory::{MemoryBudget, MemoryPermit};
pub use resample::{AreaResizer, ResampleError};

pub const GRAY_SIDE: usize = 256;
pub const GRAY_PIXELS: usize = GRAY_SIDE * GRAY_SIDE;
const FIXED_OVERHEAD_BYTES: u64 = 2 * 1024 * 1024;
const MAX_BUFFER_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("không đọc được file: {0}")]
    Io(#[from] std::io::Error),
    #[error("định dạng chưa được hỗ trợ: {0}")]
    Unsupported(String),
    #[error("file ảnh hỏng hoặc không hợp lệ: {0}")]
    Corrupt(String),
}

impl From<ResampleError> for DecodeError {
    fn from(e: ResampleError) -> Self {
        DecodeError::Corrupt(e.to_string())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    pub has_exif: bool,
    pub gray256: Box<[u8; GRAY_PIXELS]>,
}

impl std::fmt::Debug for Decoded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Decoded")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("orientation", &self.orientation)
            .field("has_exif", &self.has_exif)
            .finish_non_exhaustive()
    }
}

pub(crate) struct Raw {
    pub width: u32,
    pub height: u32,
    pub gray: Box<[u8; GRAY_PIXELS]>,
}

impl Raw {
    pub(crate) fn from_resizer(
        resizer: AreaResizer,
        width: u32,
        height: u32,
    ) -> Result<Self, DecodeError> {
        Ok(Self {
            width,
            height,
            gray: Box::new(resizer.finish()?),
        })
    }
}

pub fn decode_file(path: &Path, budget: &MemoryBudget) -> Result<Decoded, DecodeError> {
    let format = detect_format(path)?;

    let (raw, exif) = match format {
        ImageFormat::Jpeg => (jpeg::decode(path, budget)?, meta::read_for(format, path)),
        ImageFormat::Png => (
            png_stream::decode(path, budget)?,
            meta::read_for(format, path),
        ),
        ImageFormat::Tiff => tiff_stream::decode(path, budget)?,
        ImageFormat::Webp | ImageFormat::Bmp => (
            raster::decode(path, format, budget)?,
            meta::read_for(format, path),
        ),
        ImageFormat::Avif => {
            return Err(DecodeError::Unsupported(
                "AVIF chưa được bật (ADR-011)".to_owned(),
            ));
        }
    };

    let orientation = exif.orientation;
    let (width, height) = if orient::swaps_dimensions(orientation) {
        (raw.height, raw.width)
    } else {
        (raw.width, raw.height)
    };

    Ok(Decoded {
        width,
        height,
        orientation,
        has_exif: exif.has_exif,
        gray256: orient::apply(orientation, &raw.gray),
    })
}

fn detect_format(path: &Path) -> Result<ImageFormat, DecodeError> {
    let mut file = File::open(path)?;
    let mut header = [0u8; format::SNIFF_LEN];
    let mut filled = 0;
    while filled < header.len() {
        match file.read(&mut header[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    sniff(&header[..filled])
        .ok_or_else(|| DecodeError::Unsupported("không nhận ra định dạng ảnh".to_owned()))
}

fn too_large(what: &str) -> DecodeError {
    DecodeError::Unsupported(format!("{what} quá lớn để giải mã"))
}

/// Allocates a zero-filled buffer without panicking on allocation failure.
pub(crate) fn zeroed_buffer(len: usize, what: &str) -> Result<Vec<u8>, DecodeError> {
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(len).map_err(|error| {
        DecodeError::Unsupported(format!(
            "{what}: không cấp phát được bộ đệm {len} byte ({error})"
        ))
    })?;
    buffer.resize(len, 0);
    Ok(buffer)
}


#[cfg(test)]
mod allocation_tests {
    use super::*;

    #[test]
    fn allocation_failure_is_reported_instead_of_panicking() {
        assert!(matches!(
            zeroed_buffer(usize::MAX, "test buffer"),
            Err(DecodeError::Unsupported(_))
        ));
    }
}
