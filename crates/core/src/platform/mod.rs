use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thiserror::Error;

pub mod stub;
#[cfg(any(windows, test))]
mod win_path;
#[cfg(windows)]
pub mod windows;

/// Errors returned by OS-specific platform operations.
#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("operation is not supported on this platform: {0}")]
    Unsupported(&'static str),
    #[error("platform I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("platform error: {0}")]
    Other(String),
}

/// Abstraction over OS-specific capabilities so core logic stays testable on Linux.
pub trait Platform: Send + Sync {
    /// Returns `Some(true)` for SSD/NVMe, `Some(false)` for spinning HDD, or `None` if unknown.
    fn is_ssd(&self, path: &Path) -> Option<bool>;

    /// Whether [`Platform::trash`] is implemented here. The UI must not offer the
    /// Recycle Bin while this is false.
    fn supports_trash(&self) -> bool {
        false
    }

    /// Moves a file to the OS Recycle Bin / Trash.
    fn trash(&self, path: &Path) -> Result<(), PlatformError>;

    /// Opens the file manager and selects the file (`SHOpenFolderAndSelectItems` on Windows).
    fn reveal(&self, path: &Path) -> Result<(), PlatformError>;

    /// Opens the file with the OS default application (`ShellExecuteW` on Windows).
    fn open(&self, path: &Path) -> Result<(), PlatformError>;

    /// Returns true if the filesystem entry is a symlink, junction, or other reparse point
    /// that traversal must not follow.
    fn is_reparse_point(&self, metadata: &Metadata) -> bool;

    /// Normalizes a path for safe OS access (e.g. extended-length `\\?\` handling on Windows).
    fn normalize_path(&self, path: &Path) -> PathBuf {
        path.to_path_buf()
    }
}

/// Returns the default platform implementation for the current OS.
pub fn default_platform() -> Arc<dyn Platform> {
    #[cfg(windows)]
    {
        Arc::new(windows::WindowsPlatform)
    }
    #[cfg(not(windows))]
    {
        Arc::new(stub::StubPlatform)
    }
}
