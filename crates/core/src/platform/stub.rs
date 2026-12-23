use std::fs::Metadata;
use std::path::Path;

use super::{Platform, PlatformError};

/// Non-Windows stub implementation used for automated tests and CLI development on Linux.
#[derive(Debug, Default)]
pub struct StubPlatform;

impl Platform for StubPlatform {
    fn is_ssd(&self, _path: &Path) -> Option<bool> {
        None
    }

    fn trash(&self, _path: &Path) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported(
            "trash (implemented on Windows in M4)",
        ))
    }

    fn reveal(&self, _path: &Path) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported(
            "reveal (implemented on Windows in M4)",
        ))
    }

    fn open(&self, _path: &Path) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported(
            "open (implemented on Windows in M4)",
        ))
    }

    fn is_reparse_point(&self, metadata: &Metadata) -> bool {
        metadata.file_type().is_symlink()
    }
}
