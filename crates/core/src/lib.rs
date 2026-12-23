//! Core library for DupDit duplicate image detection.
//!
//! Contains all scanning, ranking, matching, caching, and file action logic
//! without any GUI dependencies.

pub mod cache;
pub mod config;
pub mod decode;
pub mod exact;
pub mod hash;
pub mod platform;
pub mod rank;
pub mod types;
pub mod walk;
