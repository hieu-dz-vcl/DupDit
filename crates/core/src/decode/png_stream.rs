//! Streaming PNG decoding: one row at a time into the area resizer.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use png::{ColorType, Decoder, DecodingError, Transformations};

use super::gray::{Layout, row_to_gray};
use super::{
    AreaResizer, DecodeError, FIXED_OVERHEAD_BYTES, MAX_BUFFER_BYTES, MemoryBudget, Raw, too_large,
};

pub(super) fn decode(path: &Path, budget: &MemoryBudget) -> Result<Raw, DecodeError> {
    let mut decoder = Decoder::new(BufReader::new(File::open(path)?));
    // Palette and tRNS become RGB(A), low bit depths become 8-bit, and 16-bit
    // samples keep their high byte (the same as a right shift by 8).
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(png_error)?;

    let (width, height, interlaced) = {
        let info = reader.info();
        (info.width, info.height, info.interlaced)
    };
    let layout = match reader.output_color_type().0 {
        ColorType::Grayscale => Layout::Gray,
        ColorType::GrayscaleAlpha => Layout::GrayAlpha,
        ColorType::Rgb => Layout::Rgb,
        ColorType::Rgba => Layout::Rgba,
        ColorType::Indexed => {
            return Err(DecodeError::Corrupt(
                "PNG: bảng màu không được mở rộng".into(),
            ));
        }
    };
    let line = reader
        .output_line_size(width)
        .ok_or_else(|| too_large("PNG"))?;

    let mut resizer = AreaResizer::new(width, height)?;
    let mut gray_row = vec![0u8; width as usize];

    if interlaced {
        // Adam7 passes cannot be consumed row by row; decode the whole frame
        // under a budget reservation made before the allocation.
        let frame = reader
            .output_buffer_size()
            .ok_or_else(|| too_large("PNG"))?;
        if frame as u64 > MAX_BUFFER_BYTES {
            return Err(too_large("PNG xen kẽ"));
        }
        let _permit = budget.acquire(FIXED_OVERHEAD_BYTES + frame as u64);
        let mut buffer = vec![0u8; frame];
        reader.next_frame(&mut buffer).map_err(png_error)?;
        for row in buffer.chunks_exact(line) {
            row_to_gray(layout, row, &mut gray_row);
            resizer.push_row(&gray_row)?;
        }
    } else {
        let _permit = budget.acquire(FIXED_OVERHEAD_BYTES + 2 * line as u64);
        for _ in 0..height {
            let row = reader
                .next_row()
                .map_err(png_error)?
                .ok_or_else(|| DecodeError::Corrupt("PNG: thiếu dữ liệu ảnh".into()))?;
            row_to_gray(layout, row.data(), &mut gray_row);
            resizer.push_row(&gray_row)?;
        }
    }

    Raw::from_resizer(resizer, width, height)
}

fn png_error(error: DecodingError) -> DecodeError {
    match error {
        DecodingError::IoError(io) => DecodeError::Io(io),
        other => DecodeError::Corrupt(format!("PNG: {other}")),
    }
}
