//! JPEG decoding with reduced-IDCT output before raster resampling.
//!
//! The JPEG decoder supports 1/2, 1/4 and 1/8 IDCT output. We request a
//! minimum short edge of 256 pixels, avoiding full-resolution RGB expansion.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use jpeg_decoder::{Decoder, PixelFormat};

use super::gray::luma601;
use super::{
    AreaResizer, DecodeError, FIXED_OVERHEAD_BYTES, MAX_BUFFER_BYTES, MemoryBudget, Raw, too_large,
};

pub(super) fn decode(path: &Path, budget: &MemoryBudget) -> Result<Raw, DecodeError> {
    let file = File::open(path)?;
    let mut decoder = Decoder::new(BufReader::new(file));
    decoder.set_max_decoding_buffer_size(usize::try_from(MAX_BUFFER_BYTES).unwrap_or(usize::MAX));
    decoder.read_info().map_err(jpeg_error)?;

    let source_info = decoder
        .info()
        .ok_or_else(|| DecodeError::Corrupt("JPEG: thiếu thông tin ảnh".into()))?;
    let (source_width, source_height) = (source_info.width, source_info.height);

    // Request only the original short axis. This guarantees that the reduced
    // image's short edge remains >= 256 whenever the source permits it.
    let (requested_width, requested_height) = requested_axis(source_width, source_height);
    let (width, height) = decoder
        .scale(requested_width, requested_height)
        .map_err(jpeg_error)?;

    let info = decoder
        .info()
        .ok_or_else(|| DecodeError::Corrupt("JPEG: thiếu thông tin ảnh".into()))?;
    let pixel_bytes = info.pixel_format.pixel_bytes();
    if info.pixel_format == PixelFormat::L16 {
        return Err(DecodeError::Unsupported(
            "JPEG xám 16-bit/lossless chưa được hỗ trợ".into(),
        ));
    }

    let frame_bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(pixel_bytes as u64))
        .ok_or_else(|| too_large("JPEG"))?;
    if frame_bytes > MAX_BUFFER_BYTES {
        return Err(too_large("JPEG sau thu nhỏ DCT"));
    }

    // Progressive JPEG keeps coefficient planes as well as decoded component
    // planes and the final raster. Reserve five times the output size so those
    // simultaneous buffers are represented in the shared worker budget.
    let reservation = FIXED_OVERHEAD_BYTES
        .checked_add(frame_bytes.saturating_mul(5))
        .ok_or_else(|| too_large("JPEG"))?;
    let _permit = budget.acquire(reservation);

    let pixels = decoder.decode().map_err(jpeg_error)?;
    let width_usize = usize::from(width);
    let expected = width_usize
        .checked_mul(usize::from(height))
        .and_then(|n| n.checked_mul(pixel_bytes))
        .ok_or_else(|| too_large("JPEG"))?;
    if pixels.len() != expected {
        return Err(DecodeError::Corrupt(format!(
            "JPEG: bộ giải mã trả {} byte, cần {expected}",
            pixels.len()
        )));
    }

    let mut resizer = AreaResizer::new(u32::from(width), u32::from(height))?;
    let mut gray_row = vec![0u8; width_usize];

    match info.pixel_format {
        PixelFormat::L8 => {
            for row in pixels.chunks_exact(width_usize) {
                resizer.push_row(row)?;
            }
        }
        PixelFormat::RGB24 => {
            for row in pixels.chunks_exact(width_usize * 3) {
                let (pixels, remainder) = row.as_chunks::<3>();
                debug_assert!(remainder.is_empty());
                for (out, rgb) in gray_row.iter_mut().zip(pixels) {
                    *out = luma601(rgb[0], rgb[1], rgb[2]);
                }
                resizer.push_row(&gray_row)?;
            }
        }
        PixelFormat::CMYK32 => {
            // jpeg-decoder returns inverted CMYK components. Convert to RGB,
            // then apply the same Rec.601 grayscale conversion as other formats.
            for row in pixels.chunks_exact(width_usize * 4) {
                let (pixels, remainder) = row.as_chunks::<4>();
                debug_assert!(remainder.is_empty());
                for (out, cmyk) in gray_row.iter_mut().zip(pixels) {
                    let k = u16::from(cmyk[3]);
                    let r = (u16::from(cmyk[0]) * k + 127) / 255;
                    let g = (u16::from(cmyk[1]) * k + 127) / 255;
                    let b = (u16::from(cmyk[2]) * k + 127) / 255;
                    *out = luma601(r as u8, g as u8, b as u8);
                }
                resizer.push_row(&gray_row)?;
            }
        }
        PixelFormat::L16 => unreachable!("16-bit JPEG was rejected before decoding"),
    }

    Raw::from_resizer(resizer, u32::from(source_width), u32::from(source_height))
}

fn requested_axis(width: u16, height: u16) -> (u16, u16) {
    if width <= height {
        (256, height)
    } else {
        (width, 256)
    }
}

fn jpeg_error(error: jpeg_decoder::Error) -> DecodeError {
    DecodeError::Corrupt(format!("JPEG: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_edge_controls_idct_scale_for_both_orientations() {
        assert_eq!(requested_axis(1200, 800), (1200, 256));
        assert_eq!(requested_axis(800, 1200), (256, 1200));
        // The original long edge forces full resolution when the short edge
        // is already below 256, instead of accidentally selecting 1/8.
        assert_eq!(requested_axis(320, 240), (320, 256));
    }

    #[test]
    fn idct_scale_keeps_small_images_full_and_reduces_large_images() {
        use std::io::Cursor;

        use dupdit_testkit::synth::{encode_jpeg_bytes, generate_photo};

        let scaled = |width, height| {
            let jpeg = encode_jpeg_bytes(&generate_photo(width, height, 19), 90);
            let mut decoder = Decoder::new(Cursor::new(jpeg));
            decoder.read_info().unwrap();
            let info = decoder.info().unwrap();
            let requested = requested_axis(info.width, info.height);
            decoder.scale(requested.0, requested.1).unwrap()
        };

        assert_eq!(scaled(320, 240), (320, 240));
        assert_eq!(scaled(1200, 800), (600, 400));
        assert_eq!(scaled(2048, 1536), (512, 384));
        assert_eq!(scaled(2048, 2048), (256, 256));
    }
}
