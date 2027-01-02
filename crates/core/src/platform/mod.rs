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

/// `text` with Windows paths written the way people know them: without the `\\?\`
/// prefix that `fs::canonicalize` puts on every scanned file.
///
/// For screens and logs only; file operations keep the original path. Volume GUID
/// and device paths have no shorter form and are left alone.
pub fn without_verbatim_prefix(text: &str) -> String {
    const VERBATIM: &str = r"\\?\";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(VERBATIM) {
        out.push_str(&rest[..at]);
        let tail = &rest[at + VERBATIM.len()..];
        rest = if let Some(share) = tail.strip_prefix(r"UNC\") {
            out.push_str(r"\\");
            share
        } else {
            if tail.as_bytes().get(1) != Some(&b':') {
                out.push_str(VERBATIM);
            }
            tail
        };
    }
    out.push_str(rest);
    out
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

#[cfg(test)]
mod display_tests {
    use super::without_verbatim_prefix;

    #[test]
    fn verbatim_prefix_is_hidden_only_where_a_plain_path_exists() {
        let show = without_verbatim_prefix;
        assert_eq!(show(r"\\?\E:\Ảnh\a.jpg"), r"E:\Ảnh\a.jpg");
        assert_eq!(show(r"\\?\UNC\nas\share\a.jpg"), r"\\nas\share\a.jpg");
        assert_eq!(
            show(r"\\?\C:\a: file changed since scan: \\?\C:\a"),
            r"C:\a: file changed since scan: C:\a"
        );
        assert_eq!(show(r"\\?\Volume{1}\a.jpg"), r"\\?\Volume{1}\a.jpg");
        assert_eq!(show("/home/a.jpg"), "/home/a.jpg");
    }
}
