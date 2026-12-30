//! Core library for DupDit duplicate image detection.
//!
//! Contains all scanning, ranking, matching, caching, and file action logic
//! without any GUI dependencies.

pub mod bk_tree;
pub mod cache;
pub mod config;
pub mod decode;
pub mod exact;
pub mod export;
pub mod file_ops;
pub mod group;
pub mod group_store;
pub mod hash;
pub mod matcher;
pub mod normalize;
pub mod phash;
pub mod pixel;
pub mod platform;
pub mod rank;
pub mod scan;
pub mod ssim;
pub mod types;
pub mod validation;
pub mod version_match;
pub mod walk;
