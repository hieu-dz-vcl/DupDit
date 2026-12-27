//! Coarse color signature (16×16 cells of opponent-color means) used to tell
//! apart images whose luminance is identical but whose colors differ
//! (color vs grayscale, equal-luma hues) and to remember whether the image
//! had transparent pixels.

use super::gray::Layout;

/// Cells per side of the signature grid.
pub const CHROMA_SIDE: usize = 16;
/// Number of cells.
pub const CHROMA_CELLS: usize = CHROMA_SIDE * CHROMA_SIDE;
/// Serialized length: two signed bytes per cell plus one transparency byte.
pub const CHROMA_BYTES: usize = CHROMA_CELLS * 2 + 1;

/// Per-cell mean of `u = (R−G)/2` and `v = ((R+G)/2 − B)/2`, plus a flag for
/// any pixel with alpha below 255.
#[derive(Clone, PartialEq, Eq)]
pub struct ChromaSig {
    pub cells: Box<[i8; CHROMA_CELLS * 2]>,
    pub transparent: bool,
}

impl std::fmt::Debug for ChromaSig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChromaSig")
            .field("transparent", &self.transparent)
            .finish_non_exhaustive()
    }
}

impl ChromaSig {
    /// Serializes to `CHROMA_BYTES` bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out: Vec<u8> = self.cells.iter().map(|v| *v as u8).collect();
        out.push(u8::from(self.transparent));
        out
    }

    /// Parses bytes produced by `to_bytes`; `None` on a wrong length.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != CHROMA_BYTES {
            return None;
        }
        let mut cells = Box::new([0i8; CHROMA_CELLS * 2]);
        for (out, b) in cells.iter_mut().zip(bytes) {
            *out = *b as i8;
        }
        Some(Self {
            cells,
            transparent: bytes[CHROMA_CELLS * 2] != 0,
        })
    }

    /// Mean over cells of `|Δu| + |Δv|`.
    pub fn distance(&self, other: &Self) -> f64 {
        let total: u32 = self
            .cells
            .iter()
            .zip(other.cells.iter())
            .map(|(a, b)| u32::from(a.abs_diff(*b)))
            .sum();
        f64::from(total) / CHROMA_CELLS as f64
    }
}

/// Streaming accumulator fed with the same rows the resizer sees.
pub(crate) struct ChromaAccumulator {
    width: usize,
    height: usize,
    y: usize,
    sum_u: Vec<i64>,
    sum_v: Vec<i64>,
    count: Vec<u32>,
    transparent: bool,
}

impl ChromaAccumulator {
    pub(crate) fn new(width: u32, height: u32) -> Self {
        Self {
            width: width as usize,
            height: height as usize,
            y: 0,
            sum_u: vec![0; CHROMA_CELLS],
            sum_v: vec![0; CHROMA_CELLS],
            count: vec![0; CHROMA_CELLS],
            transparent: false,
        }
    }

    /// Adds one interleaved 8-bit row (`width` pixels in `layout`).
    pub(crate) fn push_row(&mut self, layout: Layout, row: &[u8]) {
        if self.y >= self.height {
            return;
        }
        let cy = self.y * CHROMA_SIDE / self.height;
        self.y += 1;
        let channels = layout.channels();
        for (x, px) in row.chunks_exact(channels).take(self.width).enumerate() {
            let (r, g, b, a) = match layout {
                Layout::Gray => (px[0], px[0], px[0], 255),
                Layout::GrayAlpha => (px[0], px[0], px[0], px[1]),
                Layout::Rgb => (px[0], px[1], px[2], 255),
                Layout::Rgba => (px[0], px[1], px[2], px[3]),
            };
            let (r, g, b) = if a == 255 {
                (i32::from(r), i32::from(g), i32::from(b))
            } else {
                self.transparent = true;
                let over = |c: u8| (i32::from(c) * i32::from(a) + 255 * (255 - i32::from(a))) / 255;
                (over(r), over(g), over(b))
            };
            let cell = cy * CHROMA_SIDE + x * CHROMA_SIDE / self.width;
            self.sum_u[cell] += i64::from((r - g) / 2);
            self.sum_v[cell] += i64::from(((r + g) / 2 - b) / 2);
            self.count[cell] += 1;
        }
    }

    /// Convenience for CMYK-converted or luma-only sources.
    pub(crate) fn push_rgb_row(&mut self, row: &[u8]) {
        self.push_row(Layout::Rgb, row);
    }

    /// Finishes the signature and applies the EXIF orientation to the grid.
    pub(crate) fn finish(self, orientation: u8) -> ChromaSig {
        let mut stored = Box::new([0i8; CHROMA_CELLS * 2]);
        for cell in 0..CHROMA_CELLS {
            let n = i64::from(self.count[cell].max(1));
            let (x, y) = (cell % CHROMA_SIDE, cell / CHROMA_SIDE);
            let (nx, ny) = super::orient::displayed_position_in(CHROMA_SIDE, orientation, x, y);
            let dst = (ny * CHROMA_SIDE + nx) * 2;
            stored[dst] = (self.sum_u[cell] / n).clamp(-127, 127) as i8;
            stored[dst + 1] = (self.sum_v[cell] / n).clamp(-127, 127) as i8;
        }
        ChromaSig {
            cells: stored,
            transparent: self.transparent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::gray::luma601 as gray_of;

    fn sig(color: [u8; 3]) -> ChromaSig {
        let mut acc = ChromaAccumulator::new(32, 32);
        let row: Vec<u8> = (0..32).flat_map(|_| color).collect();
        for _ in 0..32 {
            acc.push_row(Layout::Rgb, &row);
        }
        acc.finish(1)
    }

    #[test]
    fn equal_luma_different_hue_is_far_apart() {
        assert_eq!(gray_of(200, 60, 60).abs_diff(gray_of(60, 131, 60)), 0);
        assert!(sig([200, 60, 60]).distance(&sig([60, 131, 60])) > 100.0);
    }

    #[test]
    fn gray_has_no_chroma_and_roundtrips() {
        let s = sig([90, 90, 90]);
        assert!(s.cells.iter().all(|v| *v == 0));
        assert_eq!(ChromaSig::from_bytes(&s.to_bytes()).unwrap(), s);
        assert!(ChromaSig::from_bytes(&[0; 3]).is_none());
    }

    #[test]
    fn transparency_is_flagged() {
        let mut acc = ChromaAccumulator::new(2, 1);
        acc.push_row(Layout::Rgba, &[10, 10, 10, 255, 10, 10, 10, 0]);
        assert!(acc.finish(1).transparent);
    }
}
