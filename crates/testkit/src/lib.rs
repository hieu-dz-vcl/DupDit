//! Synthetic test image generators, acceptance suite builder, and folder
//! fingerprinting utilities for DupDit tests and benchmarks.

pub mod exif;
pub mod fingerprint;
pub mod hard_negatives;
pub mod rawfile;
pub mod suite;
pub mod synth;

pub use fingerprint::{FileFingerprint, FolderFingerprint};
pub use hard_negatives::{
    HardNegativeKind, HardNegativePair, HardNegativeSuite, build_hard_negative_suite,
};
pub use suite::{AcceptanceSuite, ExpectedGroup, SuiteMatchKind, build_acceptance_suite};
