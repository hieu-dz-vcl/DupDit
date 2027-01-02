//! JPEG decoding with reduced-IDCT output before raster resampling.
//!
//! The JPEG decoder supports 1/2, 1/4 and 1/8 IDCT output. We request a
//! minimum short edge of 256 pixels, avoiding full-resolution RGB expansion.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use jpeg_decoder::{CodingProcess, Decoder, PixelFormat};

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

    // Decoded component planes and the final raster follow the (reduced) output
    // size, so reserve five times it for those simultaneous buffers.
    //
    // A progressive JPEG additionally keeps DCT coefficients for the whole
    // *source* frame: jpeg-decoder allocates them at full resolution whatever
    // the IDCT scale, so they must be reserved from the source dimensions.
    let coefficient_bytes = if info.coding_process == CodingProcess::DctProgressive {
        progressive_coefficient_bytes(source_width, source_height, pixel_bytes)
            .ok_or_else(|| too_large("JPEG progressive"))?
    } else {
        0
    };
    if coefficient_bytes > MAX_BUFFER_BYTES {
        return Err(too_large("JPEG progressive"));
    }
    let reservation = FIXED_OVERHEAD_BYTES
        .checked_add(frame_bytes.saturating_mul(5))
        .and_then(|bytes| bytes.checked_add(coefficient_bytes))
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
            // For Adobe CMYK/YCCK JPEG (what Photoshop and most tools write)
            // jpeg-decoder returns ink amounts, 0 meaning no ink. Like Pillow,
            // assume Adobe conventions for every CMYK JPEG. Convert to RGB,
            // then apply the same Rec.601 grayscale conversion as other formats.
            for row in pixels.chunks_exact(width_usize * 4) {
                let (pixels, remainder) = row.as_chunks::<4>();
                debug_assert!(remainder.is_empty());
                for (out, cmyk) in gray_row.iter_mut().zip(pixels) {
                    let paper = |ink: u8| u16::from(255 - ink);
                    let k = paper(cmyk[3]);
                    let r = (paper(cmyk[0]) * k + 127) / 255;
                    let g = (paper(cmyk[1]) * k + 127) / 255;
                    let b = (paper(cmyk[2]) * k + 127) / 255;
                    *out = luma601(r as u8, g as u8, b as u8);
                }
                resizer.push_row(&gray_row)?;
            }
        }
        PixelFormat::L16 => unreachable!("16-bit JPEG was rejected before decoding"),
    }

    Raw::from_resizer(resizer, u32::from(source_width), u32::from(source_height))
}

/// Upper bound for the `i16` coefficient planes of a progressive JPEG: 64
/// coefficients per 8×8 block for every component (chroma subsampling only
/// lowers the real figure). `None` on arithmetic overflow.
fn progressive_coefficient_bytes(width: u16, height: u16, components: usize) -> Option<u64> {
    const BYTES_PER_BLOCK: u64 = 64 * std::mem::size_of::<i16>() as u64;
    let blocks = u64::from(width)
        .div_ceil(8)
        .checked_mul(u64::from(height).div_ceil(8))?;
    blocks
        .checked_mul(BYTES_PER_BLOCK)?
        .checked_mul(u64::try_from(components).ok()?)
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
    fn adobe_cmyk_is_not_decoded_as_a_negative() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cmyk.jpg");
        // 64×64, left half red (M+Y ink), right half bare paper.
        std::fs::write(&path, include_bytes!("fixtures/cmyk_red_white.jpg")).unwrap();

        let raw = decode(&path, &MemoryBudget::new(8 * 1024 * 1024)).unwrap();

        let row = 128 * 256;
        let (red, white) = (raw.gray[row + 32], raw.gray[row + 224]);
        assert!(red.abs_diff(luma601(255, 0, 0)) <= 4, "red: {red}");
        assert!(white >= 251, "white: {white}");
    }

    #[test]
    fn short_edge_controls_idct_scale_for_both_orientations() {
        assert_eq!(requested_axis(1200, 800), (1200, 256));
        assert_eq!(requested_axis(800, 1200), (256, 1200));
        // The original long edge forces full resolution when the short edge
        // is already below 256, instead of accidentally selecting 1/8.
        assert_eq!(requested_axis(320, 240), (320, 256));
    }

    #[test]
    fn progressive_coefficients_are_sized_from_the_source_frame() {
        // 8000×6000 → 1000×750 blocks × 128 bytes × 3 components.
        assert_eq!(
            progressive_coefficient_bytes(8000, 6000, 3),
            Some(1000 * 750 * 128 * 3)
        );
        // Partial edge blocks round up.
        assert_eq!(progressive_coefficient_bytes(9, 9, 1), Some(4 * 128));
        // Far above the reduced-frame estimate that was reserved before.
        let reduced_frame = (8000u64 / 8) * (6000 / 8) * 3;
        assert!(progressive_coefficient_bytes(8000, 6000, 3).unwrap() > reduced_frame * 5);
        assert_eq!(
            progressive_coefficient_bytes(u16::MAX, u16::MAX, 4),
            Some(8192 * 8192 * 128 * 4)
        );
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
