//! Safe, user-initiated file operations (Copy, Move, Trash, Permanent Delete).
//!
//! Every operation re-checks that the target still exists as a regular file and
//! that its size and modification time still match the snapshot taken during
//! scanning. Destinations never overwrite an existing file (`name (2).ext`).

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use thiserror::Error;

use crate::platform::Platform;

/// File identity captured before the user triggers an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSnapshot {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: SystemTime,
}

impl FileSnapshot {
    /// Captures the current metadata of a regular file.
    pub fn from_path(path: PathBuf) -> io::Result<Self> {
        let meta = fs::symlink_metadata(&path)?;
        Ok(Self {
            path,
            size: meta.len(),
            mtime: meta.modified()?,
        })
    }
}

#[derive(Debug, Error)]
pub enum FileOpError {
    #[error("file does not exist: {0}")]
    Missing(PathBuf),
    #[error("path is not a regular file: {0}")]
    NotAFile(PathBuf),
    #[error("file changed since scan: {0}")]
    Modified(PathBuf),
    #[error("destination is not a directory: {0}")]
    InvalidDestination(PathBuf),
    #[error("file has no valid name: {0}")]
    InvalidFileName(PathBuf),
    #[error("platform error: {0}")]
    Platform(String),
    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOpSuccess {
    pub source: PathBuf,
    pub destination: Option<PathBuf>,
}

#[derive(Debug)]
pub struct FileOpFailure {
    pub source: PathBuf,
    pub error: FileOpError,
}

#[derive(Debug, Default)]
pub struct FileOpOutcome {
    pub succeeded: Vec<FileOpSuccess>,
    pub failed: Vec<FileOpFailure>,
}

/// Validates that `snapshot` still points to the same regular file on disk.
pub fn verify_snapshot(snapshot: &FileSnapshot) -> Result<(), FileOpError> {
    let meta = match fs::symlink_metadata(&snapshot.path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(FileOpError::Missing(snapshot.path.clone()));
        }
        Err(source) => {
            return Err(FileOpError::Io {
                path: snapshot.path.clone(),
                source,
            });
        }
    };
    if !meta.is_file() {
        return Err(FileOpError::NotAFile(snapshot.path.clone()));
    }
    let mtime = meta.modified().map_err(|source| FileOpError::Io {
        path: snapshot.path.clone(),
        source,
    })?;
    if meta.len() != snapshot.size || mtime != snapshot.mtime {
        return Err(FileOpError::Modified(snapshot.path.clone()));
    }
    Ok(())
}

/// Returns a non-existing path inside `dest_dir`, appending ` (2)`, ` (3)`, ... if needed.
pub fn unique_destination_path(dest_dir: &Path, file_name: &OsStr) -> PathBuf {
    let direct = dest_dir.join(file_name);
    if !direct.exists() {
        return direct;
    }

    let name_path = Path::new(file_name);
    let stem = name_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = name_path
        .extension()
        .map(|e| e.to_string_lossy().into_owned());

    let mut counter = 2u64;
    loop {
        let candidate_name = match &ext {
            Some(ext) if !ext.is_empty() => format!("{stem} ({counter}).{ext}"),
            _ => format!("{stem} ({counter})"),
        };
        let candidate = dest_dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Copies verified files into `dest_dir` without ever overwriting existing files.
pub fn copy_verified(items: &[FileSnapshot], dest_dir: &Path) -> FileOpOutcome {
    let mut outcome = FileOpOutcome::default();
    for item in items {
        if !dest_dir.is_dir() {
            outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error: FileOpError::InvalidDestination(dest_dir.to_path_buf()),
            });
            continue;
        }
        match copy_one(item, dest_dir) {
            Ok(destination) => outcome.succeeded.push(FileOpSuccess {
                source: item.path.clone(),
                destination: Some(destination),
            }),
            Err(error) => outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error,
            }),
        }
    }
    outcome
}

/// Moves verified files into `dest_dir` without overwriting existing files.
///
/// Falls back to copy + size verification + remove when crossing devices.
pub fn move_verified(items: &[FileSnapshot], dest_dir: &Path) -> FileOpOutcome {
    let mut outcome = FileOpOutcome::default();
    for item in items {
        if !dest_dir.is_dir() {
            outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error: FileOpError::InvalidDestination(dest_dir.to_path_buf()),
            });
            continue;
        }
        match move_one(item, dest_dir) {
            Ok(destination) => outcome.succeeded.push(FileOpSuccess {
                source: item.path.clone(),
                destination: Some(destination),
            }),
            Err(error) => outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error,
            }),
        }
    }
    outcome
}

/// Moves verified files to the OS Recycle Bin / Trash via `platform`.
///
/// Never falls back to permanent deletion when the platform returns an error.
pub fn trash_verified(items: &[FileSnapshot], platform: &dyn Platform) -> FileOpOutcome {
    let mut outcome = FileOpOutcome::default();
    for item in items {
        if let Err(error) = verify_snapshot(item) {
            outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error,
            });
            continue;
        }
        match platform.trash(&item.path) {
            Ok(()) => outcome.succeeded.push(FileOpSuccess {
                source: item.path.clone(),
                destination: None,
            }),
            Err(error) => outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error: FileOpError::Platform(error.to_string()),
            }),
        }
    }
    outcome
}

/// Permanently deletes verified files. Call only after explicit user confirmation.
pub fn delete_permanent_verified(items: &[FileSnapshot]) -> FileOpOutcome {
    let mut outcome = FileOpOutcome::default();
    for item in items {
        if let Err(error) = verify_snapshot(item) {
            outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error,
            });
            continue;
        }
        match fs::remove_file(&item.path) {
            Ok(()) => outcome.succeeded.push(FileOpSuccess {
                source: item.path.clone(),
                destination: None,
            }),
            Err(source) => outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error: FileOpError::Io {
                    path: item.path.clone(),
                    source,
                },
            }),
        }
    }
    outcome
}

fn copy_one(item: &FileSnapshot, dest_dir: &Path) -> Result<PathBuf, FileOpError> {
    verify_snapshot(item)?;
    let file_name = item
        .path
        .file_name()
        .ok_or_else(|| FileOpError::InvalidFileName(item.path.clone()))?;
    let destination = unique_destination_path(dest_dir, file_name);
    fs::copy(&item.path, &destination).map_err(|source| FileOpError::Io {
        path: destination.clone(),
        source,
    })?;
    Ok(destination)
}

fn move_one(item: &FileSnapshot, dest_dir: &Path) -> Result<PathBuf, FileOpError> {
    verify_snapshot(item)?;
    let file_name = item
        .path
        .file_name()
        .ok_or_else(|| FileOpError::InvalidFileName(item.path.clone()))?;
    let destination = unique_destination_path(dest_dir, file_name);
    match fs::rename(&item.path, &destination) {
        Ok(()) => Ok(destination),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            let copied = fs::copy(&item.path, &destination).map_err(|source| FileOpError::Io {
                path: destination.clone(),
                source,
            })?;
            if copied != item.size {
                let _ = fs::remove_file(&destination);
                return Err(FileOpError::Modified(item.path.clone()));
            }
            fs::remove_file(&item.path).map_err(|source| FileOpError::Io {
                path: item.path.clone(),
                source,
            })?;
            Ok(destination)
        }
        Err(source) => Err(FileOpError::Io {
            path: item.path.clone(),
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::default_platform;
    use tempfile::tempdir;

    fn write_file(path: &Path, bytes: &[u8]) -> FileSnapshot {
        fs::write(path, bytes).unwrap();
        FileSnapshot::from_path(path.to_path_buf()).unwrap()
    }

    #[test]
    fn unique_destination_appends_counter_and_keeps_unicode_names() {
        let dir = tempdir().unwrap();
        let name = OsStr::new("Ảnh đẹp.png");
        let first = unique_destination_path(dir.path(), name);
        assert_eq!(first, dir.path().join("Ảnh đẹp.png"));
        fs::write(&first, b"1").unwrap();

        let second = unique_destination_path(dir.path(), name);
        assert_eq!(second, dir.path().join("Ảnh đẹp (2).png"));
        fs::write(&second, b"2").unwrap();

        let third = unique_destination_path(dir.path(), name);
        assert_eq!(third, dir.path().join("Ảnh đẹp (3).png"));

        let no_ext = OsStr::new("README");
        fs::write(dir.path().join("README"), b"a").unwrap();
        assert_eq!(
            unique_destination_path(dir.path(), no_ext),
            dir.path().join("README (2)")
        );
    }

    #[test]
    fn copy_verified_does_not_overwrite_and_preserves_source() {
        let src_dir = tempdir().unwrap();
        let dest_dir = tempdir().unwrap();
        let src_file = src_dir.path().join("photo.jpg");
        let snapshot = write_file(&src_file, b"new-content");
        fs::write(dest_dir.path().join("photo.jpg"), b"existing").unwrap();

        let outcome = copy_verified(&[snapshot], dest_dir.path());
        assert_eq!(outcome.succeeded.len(), 1);
        assert!(outcome.failed.is_empty());
        assert_eq!(
            outcome.succeeded[0].destination,
            Some(dest_dir.path().join("photo (2).jpg"))
        );
        assert_eq!(fs::read(&src_file).unwrap(), b"new-content");
        assert_eq!(
            fs::read(dest_dir.path().join("photo.jpg")).unwrap(),
            b"existing"
        );
        assert_eq!(
            fs::read(dest_dir.path().join("photo (2).jpg")).unwrap(),
            b"new-content"
        );
    }

    #[test]
    fn copy_and_delete_skip_modified_and_missing_files() {
        let src_dir = tempdir().unwrap();
        let dest_dir = tempdir().unwrap();
        let changed = src_dir.path().join("changed.png");
        let missing = src_dir.path().join("missing.png");
        let changed_snap = write_file(&changed, b"before");
        let missing_snap = write_file(&missing, b"gone");

        fs::write(&changed, b"after-change").unwrap();
        fs::remove_file(&missing).unwrap();

        let outcome = copy_verified(&[changed_snap.clone(), missing_snap], dest_dir.path());
        assert!(outcome.succeeded.is_empty());
        assert_eq!(outcome.failed.len(), 2);
        assert!(matches!(outcome.failed[0].error, FileOpError::Modified(_)));
        assert!(matches!(outcome.failed[1].error, FileOpError::Missing(_)));

        let del = delete_permanent_verified(&[changed_snap]);
        assert!(del.succeeded.is_empty());
        assert!(changed.exists());
    }

    #[test]
    fn move_verified_moves_without_overwriting_existing_target() {
        let src_dir = tempdir().unwrap();
        let dest_dir = tempdir().unwrap();
        let src_file = src_dir.path().join("img.png");
        let snapshot = write_file(&src_file, b"moved");
        fs::write(dest_dir.path().join("img.png"), b"keep").unwrap();

        let outcome = move_verified(&[snapshot], dest_dir.path());
        assert_eq!(outcome.succeeded.len(), 1);
        assert!(outcome.failed.is_empty());
        assert!(!src_file.exists());
        assert_eq!(fs::read(dest_dir.path().join("img.png")).unwrap(), b"keep");
        assert_eq!(
            fs::read(dest_dir.path().join("img (2).png")).unwrap(),
            b"moved"
        );
    }

    #[test]
    fn trash_verified_reports_unsupported_without_deleting_file() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("safe.png");
        let snapshot = write_file(&file, b"keep-me");
        let platform = default_platform();

        let outcome = trash_verified(&[snapshot], platform.as_ref());
        assert!(outcome.succeeded.is_empty());
        assert_eq!(outcome.failed.len(), 1);
        assert!(file.exists());
    }
}
