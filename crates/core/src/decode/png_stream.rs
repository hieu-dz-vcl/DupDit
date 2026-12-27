//! Streaming PNG decoding: one row at a time into the area resizer.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use png::{ColorType, Decoder, DecodingError, Transformations};

use super::gray::{Layout, row_to_gray};
use super::{
    AreaResizer, DecodeError, FIXED_OVERHEAD_BYTES, MAX_BUFFER_BYTES, MemoryBudget, Raw, too_large,
    zeroed_buffer,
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
    if line as u64 > MAX_BUFFER_BYTES {
        return Err(too_large("PNG một dòng"));
    }

    if interlaced {
        // Adam7 passes cannot be consumed row by row; decode the whole frame
        // under a budget reservation made before any large allocation.
        let frame = reader
            .output_buffer_size()
            .ok_or_else(|| too_large("PNG"))?;
        let frame_bytes = u64::try_from(frame).map_err(|_| too_large("PNG"))?;
        if frame_bytes > MAX_BUFFER_BYTES {
            return Err(too_large("PNG xen kẽ"));
        }
        let row_bytes = u64::try_from(line)
            .ok()
            .and_then(|n| n.checked_add(u64::from(width)))
            .ok_or_else(|| too_large("PNG"))?;
        let reservation = FIXED_OVERHEAD_BYTES
            .checked_add(frame_bytes)
            .and_then(|n| n.checked_add(row_bytes))
            .ok_or_else(|| too_large("PNG"))?;
        let _permit = budget.acquire(reservation);

        let mut resizer = AreaResizer::new(width, height)?;
        let mut chroma = super::chroma::ChromaAccumulator::new(width, height);
        let mut gray_row = zeroed_buffer(width as usize, "PNG dòng xám")?;
        let mut buffer = zeroed_buffer(frame, "PNG xen kẽ")?;
        reader.next_frame(&mut buffer).map_err(png_error)?;
        for row in buffer.chunks_exact(line) {
            chroma.push_row(layout, row);
            row_to_gray(layout, row, &mut gray_row);
            resizer.push_row(&gray_row)?;
        }
        Ok(Raw::from_resizer(resizer, width, height)?.with_chroma(chroma))
    } else {
        let line_bytes = u64::try_from(line).map_err(|_| too_large("PNG"))?;
        let row_bytes = line_bytes
            .checked_mul(2)
            .and_then(|n| n.checked_add(u64::from(width)))
            .ok_or_else(|| too_large("PNG"))?;
        let reservation = FIXED_OVERHEAD_BYTES
            .checked_add(row_bytes)
            .ok_or_else(|| too_large("PNG"))?;
        let _permit = budget.acquire(reservation);

        let mut resizer = AreaResizer::new(width, height)?;
        let mut chroma = super::chroma::ChromaAccumulator::new(width, height);
        let mut gray_row = zeroed_buffer(width as usize, "PNG dòng xám")?;
        for _ in 0..height {
            let row = reader
                .next_row()
                .map_err(png_error)?
                .ok_or_else(|| DecodeError::Corrupt("PNG: thiếu dữ liệu ảnh".into()))?;
            chroma.push_row(layout, row.data());
            row_to_gray(layout, row.data(), &mut gray_row);
            resizer.push_row(&gray_row)?;
        }
        Ok(Raw::from_resizer(resizer, width, height)?.with_chroma(chroma))
    }
}

fn png_error(error: DecodingError) -> DecodeError {
    match error {
        DecodingError::IoError(io) => DecodeError::Io(io),
        other => DecodeError::Corrupt(format!("PNG: {other}")),
    }
}
