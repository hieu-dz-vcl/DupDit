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
pub mod group;
pub mod group_store;
pub mod hash;
pub mod index;
pub mod matcher;
pub mod pdq;
pub mod pixel;
pub mod platform;
pub mod rank;
pub mod scan;
pub mod types;
pub mod validation;
pub mod walk;
