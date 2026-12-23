//! Image decoding and normalization.
//!
//! Every supported file is reduced to a 256×256 grayscale matrix (ADR-004) plus
//! the metadata the matcher needs. Decoders stream rows into [`AreaResizer`]
//! wherever the format allows, so peak memory does not grow with image size.

pub mod format;
pub mod gray;
pub mod memory;
pub mod meta;
pub mod orient;
pub mod resample;

pub use format::{ImageFormat, sniff};
pub use memory::{MemoryBudget, MemoryPermit};
pub use resample::{AreaResizer, ResampleError};

/// Side length of the normalized grayscale matrix.
pub const GRAY_SIDE: usize = 256;
/// Number of pixels in the normalized grayscale matrix.
pub const GRAY_PIXELS: usize = GRAY_SIDE * GRAY_SIDE;
