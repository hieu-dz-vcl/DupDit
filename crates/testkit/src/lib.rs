//! Synthetic test image generators, acceptance suite builder, and folder
//! fingerprinting utilities for DupDit tests and benchmarks.

pub mod corpus;
pub mod exif;
pub mod fingerprint;
pub mod icc;
pub mod rawfile;
pub mod suite;
pub mod synth;

pub use fingerprint::{FileFingerprint, FolderFingerprint};
pub use suite::{AcceptanceSuite, ExpectedGroup, SuiteMatchKind, build_acceptance_suite};
