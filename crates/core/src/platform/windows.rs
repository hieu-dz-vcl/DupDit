use std::fs::Metadata;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::{Platform, PlatformError};

/// Windows `FILE_ATTRIBUTE_REPARSE_POINT` flag (covers symlinks and directory junctions).
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// Windows implementation of [`Platform`].
///
/// Recycle Bin, Explorer selection, default-app launch, and SSD detection will be
/// filled in during M1f/M4.
#[derive(Debug, Default)]
pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn is_ssd(&self, _path: &Path) -> Option<bool> {
        // TODO(M1f): query IOCTL_STORAGE_QUERY_PROPERTY (seek penalty).
        None
    }

    fn trash(&self, _path: &Path) -> Result<(), PlatformError> {
        // TODO(M4): IFileOperation / trash crate.
        Err(PlatformError::Unsupported("trash (planned for M4)"))
    }

    fn reveal(&self, _path: &Path) -> Result<(), PlatformError> {
        // TODO(M4): SHOpenFolderAndSelectItems.
        Err(PlatformError::Unsupported("reveal (planned for M4)"))
    }

    fn open(&self, _path: &Path) -> Result<(), PlatformError> {
        // TODO(M4): ShellExecuteW.
        Err(PlatformError::Unsupported("open (planned for M4)"))
    }

    fn is_reparse_point(&self, metadata: &Metadata) -> bool {
        metadata.file_type().is_symlink()
            || (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }

    fn normalize_path(&self, path: &Path) -> PathBuf {
        path.to_path_buf()
    }
}
