//! Image decoding and normalization primitives.

pub mod memory;
pub mod resample;

pub use memory::{MemoryBudget, MemoryPermit};
pub use resample::{AreaResizer, ResampleError};
