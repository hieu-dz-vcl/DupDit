//! TIFF decoding one strip (or one row of tiles) at a time.
//!
//! Memory is bounded by the largest chunk, not by the image: scanners and CAD
//! plotters normally write many small strips or tiles. A file that stores the
//! whole image as a single strip still decodes, with that strip reserved from
//! the [`MemoryBudget`].

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

use tiff::ColorType;
use tiff::TiffError;
use tiff::decoder::{ChunkType, Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

use super::gray::{Layout, narrow_row16, row_to_gray};
use super::meta::ExifMeta;
use super::orient;
use super::{
    AreaResizer, DecodeError, FIXED_OVERHEAD_BYTES, MAX_BUFFER_BYTES, MemoryBudget, Raw, too_large,
    zeroed_buffer,
};

/// EXIF `DateTimeOriginal`, stored in the Exif sub-IFD.
const DATE_TIME_ORIGINAL: u16 = 0x9003;
/// Upper bound for a single IFD value (strip/tile offset tables can be large).
const IFD_VALUE_LIMIT_BYTES: usize = 64 * 1024 * 1024;
/// `PlanarConfiguration` value for separate colour planes.
const PLANAR_SEPARATE: u16 = 2;

pub(super) fn decode(path: &Path, budget: &MemoryBudget) -> Result<(Raw, ExifMeta), DecodeError> {
    let mut decoder = Decoder::new(BufReader::new(File::open(path)?)).map_err(tiff_error)?;
    let (width, height) = decoder.dimensions().map_err(tiff_error)?;
    let (layout, bits) = sample_layout(decoder.colortype().map_err(tiff_error)?)?;

    let chunk_type = decoder.get_chunk_type();
    let (nominal_w, nominal_h) = decoder.chunk_dimensions();
    // A file may declare one strip of "infinite" height; clip to the real image.
    let chunk_w = nominal_w.min(width);
    let chunk_h = nominal_h.min(height);

    let samples = layout.channels() as u64;
    let native_row_bits = u64::from(chunk_w)
        .checked_mul(samples)
        .and_then(|n| n.checked_mul(u64::from(bits)))
        .ok_or_else(|| too_large("TIFF strip/tile"))?;
    let native_bytes = native_row_bits
        .div_ceil(8)
        .checked_mul(u64::from(chunk_h))
        .ok_or_else(|| too_large("TIFF strip/tile"))?;
    // A strip can be converted and pushed row by row. Tiles need one complete
    // tile-row buffer so horizontal pieces can be assembled before resampling.
    let gray_rows = match &chunk_type {
        ChunkType::Strip => 1,
        ChunkType::Tile => chunk_h,
    };
    let gray_bytes = u64::from(width) * u64::from(gray_rows);
    let scratch_bytes = 2 * u64::from(width) * samples;
    if native_bytes > MAX_BUFFER_BYTES || gray_bytes > MAX_BUFFER_BYTES {
        return Err(too_large("TIFF strip/tile"));
    }

    let mut limits = Limits::default();
    limits.decoding_buffer_size = usize::try_from(native_bytes)
        .map_err(|_| too_large("TIFF strip/tile"))?
        .max(limits.decoding_buffer_size);
    limits.ifd_value_size = IFD_VALUE_LIMIT_BYTES;
    let mut decoder = decoder.with_limits(limits);

    // Apply the IFD value limit before reading optional tags or EXIF sub-IFDs.
    let planar = decoder
        .find_tag_unsigned::<u16>(Tag::PlanarConfiguration)
        .map_err(tiff_error)?;
    if layout.channels() > 1 && planar == Some(PLANAR_SEPARATE) {
        return Err(DecodeError::Unsupported(
            "TIFF tách mặt phẳng màu (planar) chưa được hỗ trợ".into(),
        ));
    }
    let meta = read_meta(&mut decoder);

    let _permit = budget.acquire(FIXED_OVERHEAD_BYTES + native_bytes + gray_bytes + scratch_bytes);

    let gray_len = usize::try_from(gray_bytes).map_err(|_| too_large("TIFF buffer xám"))?;
    let row8_len = (width as usize)
        .checked_mul(layout.channels())
        .ok_or_else(|| too_large("TIFF dòng giải mã"))?;
    let mut resizer = AreaResizer::new(width, height)?;
    let mut gray = zeroed_buffer(gray_len, "TIFF buffer xám")?;
    let mut row8 = zeroed_buffer(row8_len, "TIFF dòng giải mã")?;
    let format = ChunkFormat { layout, bits };

    match chunk_type {
        ChunkType::Strip => {
            let strips = decoder.strip_count().map_err(tiff_error)?;
            for index in 0..strips {
                let (cw, ch) = decoder.chunk_data_dimensions(index);
                let data = decoder.read_chunk(index).map_err(tiff_error)?;
                if cw != width {
                    return Err(DecodeError::Corrupt(
                        "TIFF: strip không đủ chiều rộng".into(),
                    ));
                }
                format.push_rows(
                    &data,
                    cw as usize,
                    ch as usize,
                    &mut resizer,
                    &mut row8,
                    &mut gray,
                )?;
            }
        }
        ChunkType::Tile => {
            let across = width.div_ceil(nominal_w);
            let down = height.div_ceil(nominal_h);
            let stride = width as usize;
            for tile_row in 0..down {
                let mut rows = 0;
                for tile_col in 0..across {
                    let index = tile_row * across + tile_col;
                    let (cw, ch) = decoder.chunk_data_dimensions(index);
                    let data = decoder.read_chunk(index).map_err(tiff_error)?;
                    let x_offset = (tile_col * nominal_w) as usize;
                    format.to_gray(
                        &data,
                        cw as usize,
                        ch as usize,
                        &mut gray,
                        stride,
                        x_offset,
                        &mut row8,
                    )?;
                    rows = ch as usize;
                }
                for row in gray.chunks_exact(stride).take(rows) {
                    resizer.push_row(row)?;
                }
            }
        }
    }

    Ok((Raw::from_resizer(resizer, width, height)?, meta))
}

/// Per-pixel layout of the samples the `tiff` crate hands back.
struct ChunkFormat {
    layout: Layout,
    bits: u8,
}

impl ChunkFormat {
    /// Converts a strip to grayscale one row at a time, immediately feeding the
    /// resizer so a single large strip does not require a second full-height buffer.
    fn push_rows(
        &self,
        data: &DecodingResult,
        cw: usize,
        ch: usize,
        resizer: &mut AreaResizer,
        row8: &mut [u8],
        gray_row: &mut [u8],
    ) -> Result<(), DecodeError> {
        let samples = self.layout.channels();
        let row_len = cw * samples;
        let bad = || DecodeError::Corrupt("TIFF: dữ liệu không khớp kiểu màu".into());

        for r in 0..ch {
            match (data, self.bits) {
                (DecodingResult::U8(buf), 8) => {
                    let row = buf.get(r * row_len..(r + 1) * row_len).ok_or_else(bad)?;
                    row_to_gray(self.layout, row, gray_row);
                }
                (DecodingResult::U16(buf), 16) => {
                    let row = buf.get(r * row_len..(r + 1) * row_len).ok_or_else(bad)?;
                    let narrow = &mut row8[..row_len];
                    narrow_row16(row, narrow);
                    row_to_gray(self.layout, narrow, gray_row);
                }
                (DecodingResult::U8(buf), 1 | 2 | 4) => {
                    let bits = usize::from(self.bits);
                    let row_bytes = (cw * bits).div_ceil(8);
                    let row = buf
                        .get(r * row_bytes..(r + 1) * row_bytes)
                        .ok_or_else(bad)?;
                    unpack_gray(row, bits, gray_row);
                }
                _ => return Err(bad()),
            }
            resizer.push_row(gray_row)?;
        }
        Ok(())
    }

    /// Converts one decoded chunk (`cw`×`ch` pixels) to gray, writing row `r`
    /// at `dest[r * stride + x_offset ..][..cw]`.
    #[allow(clippy::too_many_arguments)]
    fn to_gray(
        &self,
        data: &DecodingResult,
        cw: usize,
        ch: usize,
        dest: &mut [u8],
        stride: usize,
        x_offset: usize,
        row8: &mut [u8],
    ) -> Result<(), DecodeError> {
        let samples = self.layout.channels();
        let row_len = cw * samples;
        let bad = || DecodeError::Corrupt("TIFF: dữ liệu không khớp kiểu màu".into());

        for r in 0..ch {
            let start = r * stride + x_offset;
            let out = dest.get_mut(start..start + cw).ok_or_else(bad)?;
            match (data, self.bits) {
                (DecodingResult::U8(buf), 8) => {
                    let row = buf.get(r * row_len..(r + 1) * row_len).ok_or_else(bad)?;
                    row_to_gray(self.layout, row, out);
                }
                (DecodingResult::U16(buf), 16) => {
                    let row = buf.get(r * row_len..(r + 1) * row_len).ok_or_else(bad)?;
                    let narrow = &mut row8[..row_len];
                    narrow_row16(row, narrow);
                    row_to_gray(self.layout, narrow, out);
                }
                (DecodingResult::U8(buf), 1 | 2 | 4) => {
                    let bits = usize::from(self.bits);
                    let row_bytes = (cw * bits).div_ceil(8);
                    let row = buf
                        .get(r * row_bytes..(r + 1) * row_bytes)
                        .ok_or_else(bad)?;
                    unpack_gray(row, bits, out);
                }
                _ => return Err(bad()),
            }
        }
        Ok(())
    }
}

/// Expands MSB-first packed 1/2/4-bit gray samples to 8-bit.
fn unpack_gray(row: &[u8], bits: usize, out: &mut [u8]) {
    let mask = (1u16 << bits) - 1;
    for (x, pixel) in out.iter_mut().enumerate() {
        let bit = x * bits;
        let shift = 8 - bits - (bit % 8);
        let value = u16::from(row[bit / 8] >> shift) & mask;
        *pixel = (value * 255 / mask) as u8;
    }
}

fn sample_layout(color: ColorType) -> Result<(Layout, u8), DecodeError> {
    match color {
        ColorType::Gray(b @ (1 | 2 | 4 | 8 | 16)) => Ok((Layout::Gray, b)),
        ColorType::GrayA(b @ (8 | 16)) => Ok((Layout::GrayAlpha, b)),
        ColorType::RGB(b @ (8 | 16)) => Ok((Layout::Rgb, b)),
        ColorType::RGBA(b @ (8 | 16)) => Ok((Layout::Rgba, b)),
        other => Err(DecodeError::Unsupported(format!(
            "TIFF kiểu màu {other:?} chưa được hỗ trợ"
        ))),
    }
}

/// Reads Orientation, Make, Model (IFD0) and DateTimeOriginal (Exif sub-IFD).
///
/// This goes through the TIFF decoder because the EXIF reader would load the
/// entire file into memory. Failures simply mean "no metadata".
fn read_meta<R: Read + Seek>(decoder: &mut Decoder<R>) -> ExifMeta {
    let orientation = decoder
        .find_tag_unsigned::<u32>(Tag::Orientation)
        .ok()
        .flatten()
        .map_or(orient::ORIENTATION_NORMAL, orient::sanitize);

    let mut has_exif = [Tag::Make, Tag::Model]
        .into_iter()
        .any(|tag| matches!(decoder.find_tag(tag), Ok(Some(_))));
    if !has_exif {
        has_exif = has_date_time_original(decoder);
    }

    ExifMeta {
        orientation,
        has_exif,
    }
}

fn has_date_time_original<R: Read + Seek>(decoder: &mut Decoder<R>) -> bool {
    let Ok(Some(value)) = decoder.find_tag(Tag::ExifDirectory) else {
        return false;
    };
    let Ok(pointer) = value.into_ifd_pointer() else {
        return false;
    };
    let Ok(directory) = decoder.read_directory(pointer) else {
        return false;
    };
    matches!(
        decoder
            .read_directory_tags(&directory)
            .find_tag(Tag::Unknown(DATE_TIME_ORIGINAL)),
        Ok(Some(_))
    )
}

fn tiff_error(error: TiffError) -> DecodeError {
    match error {
        TiffError::IoError(io) => DecodeError::Io(io),
        TiffError::UnsupportedError(e) => DecodeError::Unsupported(format!("TIFF: {e}")),
        other => DecodeError::Corrupt(format!("TIFF: {other}")),
    }
}
