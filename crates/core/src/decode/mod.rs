//! Image decoding and normalization.
//!
//! Every supported file is reduced to a 256×256 grayscale matrix (ADR-004) plus
//! the metadata the matcher needs. Decoders stream rows into [`AreaResizer`]
//! wherever the format allows, so peak memory does not grow with image size.
//!
//! | Format | Strategy |
//! |---|---|
//! | PNG | row by row (interlaced PNG falls back to a budgeted full frame) |
//! | TIFF | one strip, or one row of tiles, at a time |
//! | JPEG, WebP, BMP | full decode through the `image` crate, reserved from the budget |

pub mod format;
pub mod gray;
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

/// Side length of the normalized grayscale matrix.
pub const GRAY_SIDE: usize = 256;
/// Number of pixels in the normalized grayscale matrix.
pub const GRAY_PIXELS: usize = GRAY_SIDE * GRAY_SIDE;

/// Memory every decoder reserves on top of its row or frame buffers: the
/// resampler accumulator (512 KiB) plus decompressor windows and slack.
const FIXED_OVERHEAD_BYTES: u64 = 2 * 1024 * 1024;

/// Largest single buffer (frame, strip or tile) any decoder may allocate.
const MAX_BUFFER_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Why a file could not be decoded. `scan` records the message in `skipped.txt`.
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

/// Result of decoding one image file.
#[derive(Clone, PartialEq, Eq)]
pub struct Decoded {
    /// Width after EXIF orientation (swapped with `height` for orientations 5..=8).
    pub width: u32,
    /// Height after EXIF orientation.
    pub height: u32,
    /// EXIF Orientation in `1..=8` that was applied to `gray256`.
    pub orientation: u8,
    /// True when Make, Model or DateTimeOriginal is present in EXIF.
    pub has_exif: bool,
    /// Area-averaged 256×256 grayscale image, already oriented.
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

/// Pixels reduced to 256×256, before orientation is applied.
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

/// Decodes `path` to a normalized grayscale matrix and metadata.
///
/// The container is chosen from the file's magic bytes, not its extension.
/// Memory-hungry steps reserve bytes from `budget` first and release them on
/// return, so many threads can call this concurrently within one global limit.
pub fn decode_file(path: &Path, budget: &MemoryBudget) -> Result<Decoded, DecodeError> {
    let format = detect_format(path)?;

    let (raw, exif) = match format {
        ImageFormat::Png => (
            png_stream::decode(path, budget)?,
            meta::read_for(format, path),
        ),
        ImageFormat::Tiff => tiff_stream::decode(path, budget)?,
        ImageFormat::Jpeg | ImageFormat::Webp | ImageFormat::Bmp => (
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

/// Error for an image whose buffers would exceed [`MAX_BUFFER_BYTES`].
fn too_large(what: &str) -> DecodeError {
    DecodeError::Unsupported(format!("{what} quá lớn để giải mã"))
}
