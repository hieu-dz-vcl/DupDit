//! Safe, user-initiated file operations (Copy, Move, Trash, Permanent Delete).
//!
//! Every operation re-checks that the target still exists as a regular file and
//! that its size and modification time still match the snapshot taken during
//! scanning. Destinations never overwrite an existing file (`name (2).ext`).

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use thiserror::Error;

use crate::platform::{Platform, PlatformError};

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
    #[error("file is already in the destination folder: {0}")]
    AlreadyInDestination(PathBuf),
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

/// Returns a path inside `dest_dir` that no entry uses, appending ` (2)`, ` (3)`,
/// ... if needed. A dangling symlink counts as an entry.
///
/// The name is not reserved; file operations use [`reserve_destination`].
pub fn unique_destination_path(dest_dir: &Path, file_name: &OsStr) -> PathBuf {
    let mut counter = 1u64;
    loop {
        let candidate = dest_dir.join(numbered_name(file_name, counter));
        if fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
        counter += 1;
    }
}

/// `file_name` itself for 1, otherwise `stem (counter).ext`.
fn numbered_name(file_name: &OsStr, counter: u64) -> OsString {
    if counter == 1 {
        return file_name.to_os_string();
    }
    let name_path = Path::new(file_name);
    let mut name = name_path.file_stem().unwrap_or_default().to_os_string();
    name.push(format!(" ({counter})"));
    if let Some(ext) = name_path.extension().filter(|ext| !ext.is_empty()) {
        name.push(".");
        name.push(ext);
    }
    name
}

/// Atomically claims a free name in `dest_dir` by creating an empty placeholder,
/// so a copy or rename can only ever replace a file this operation created.
fn reserve_destination(dest_dir: &Path, file_name: &OsStr) -> Result<PathBuf, FileOpError> {
    let mut counter = 1u64;
    loop {
        let candidate = dest_dir.join(numbered_name(file_name, counter));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => return Ok(candidate),
            // Taken (file, directory or symlink): try the next number.
            Err(_) if fs::symlink_metadata(&candidate).is_ok() => counter += 1,
            Err(source) => {
                return Err(FileOpError::Io {
                    path: candidate,
                    source,
                });
            }
        }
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
/// Refuses every item unless [`Platform::supports_trash`] is true, and never falls
/// back to permanent deletion when the platform returns an error.
pub fn trash_verified(items: &[FileSnapshot], platform: &dyn Platform) -> FileOpOutcome {
    let mut outcome = FileOpOutcome::default();
    for item in items {
        if !platform.supports_trash() {
            outcome.failed.push(FileOpFailure {
                source: item.path.clone(),
                error: FileOpError::Platform(PlatformError::Unsupported("trash").to_string()),
            });
            continue;
        }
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
    let destination = reserve_destination(dest_dir, file_name)?;
    copy_into_reserved(item, &destination)?;
    Ok(destination)
}

/// Copies `item` over the placeholder at `destination` and checks that the source
/// still matches its snapshot afterwards. On failure the destination is removed.
fn copy_into_reserved(item: &FileSnapshot, destination: &Path) -> Result<(), FileOpError> {
    let result = fs::copy(&item.path, destination)
        .map_err(|source| FileOpError::Io {
            path: destination.to_path_buf(),
            source,
        })
        .and_then(|copied| {
            if copied != item.size {
                return Err(FileOpError::Modified(item.path.clone()));
            }
            verify_snapshot(item)
        });
    if result.is_err() {
        let _ = fs::remove_file(destination);
    }
    result
}

fn move_one(item: &FileSnapshot, dest_dir: &Path) -> Result<PathBuf, FileOpError> {
    verify_snapshot(item)?;
    let file_name = item
        .path
        .file_name()
        .ok_or_else(|| FileOpError::InvalidFileName(item.path.clone()))?;
    if is_in_directory(&item.path, dest_dir) {
        return Err(FileOpError::AlreadyInDestination(item.path.clone()));
    }
    let destination = reserve_destination(dest_dir, file_name)?;
    match fs::rename(&item.path, &destination) {
        Ok(()) => Ok(destination),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_into_reserved(item, &destination)?;
            remove_moved_source(item, &destination, |path| fs::remove_file(path))?;
            Ok(destination)
        }
        Err(source) => {
            let _ = fs::remove_file(&destination);
            Err(FileOpError::Io {
                path: item.path.clone(),
                source,
            })
        }
    }
}

/// Last step of a cross-device move. If the source cannot be removed (for example it
/// is open in another program), the move failed, so the copy is taken back. The copy
/// is kept when the source no longer matches: it may be the only good one left.
fn remove_moved_source(
    item: &FileSnapshot,
    destination: &Path,
    remove: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), FileOpError> {
    remove(&item.path).map_err(|source| {
        if verify_snapshot(item).is_ok() {
            let _ = fs::remove_file(destination);
        }
        FileOpError::Io {
            path: item.path.clone(),
            source,
        }
    })
}

fn is_in_directory(path: &Path, directory: &Path) -> bool {
    let parent = path.parent().and_then(|p| fs::canonicalize(p).ok());
    parent.is_some() && parent == fs::canonicalize(directory).ok()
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
    fn failed_cross_device_move_takes_the_copy_back_only_if_the_source_survives() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("a.png");
        let copy = dir.path().join("copy.png");
        let snapshot = write_file(&source, b"data");
        let locked = || Err(io::Error::from(io::ErrorKind::PermissionDenied));

        fs::write(&copy, b"data").unwrap();
        assert!(remove_moved_source(&snapshot, &copy, |_| locked()).is_err());
        assert!(source.exists());
        assert!(!copy.exists(), "a failed move must not leave a copy behind");

        fs::write(&copy, b"data").unwrap();
        fs::remove_file(&source).unwrap();
        assert!(remove_moved_source(&snapshot, &copy, |_| locked()).is_err());
        assert!(copy.exists(), "the copy may be the only one left");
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

    #[cfg(unix)]
    #[test]
    fn copy_and_move_skip_a_name_held_by_a_dangling_symlink() {
        use std::os::unix::fs::symlink;

        let src_dir = tempdir().unwrap();
        let dest_dir = tempdir().unwrap();
        let elsewhere = tempdir().unwrap();
        let target = elsewhere.path().join("outside.jpg");
        let link = dest_dir.path().join("photo.jpg");
        symlink(&target, &link).unwrap();

        let source = src_dir.path().join("photo.jpg");
        let copied = copy_verified(&[write_file(&source, b"data")], dest_dir.path());
        assert_eq!(
            copied.succeeded[0].destination,
            Some(dest_dir.path().join("photo (2).jpg"))
        );
        assert!(!target.exists(), "copy wrote through the link");

        let moved = move_verified(&[FileSnapshot::from_path(source).unwrap()], dest_dir.path());
        assert_eq!(
            moved.succeeded[0].destination,
            Some(dest_dir.path().join("photo (3).jpg"))
        );
        assert_eq!(fs::read_link(&link).unwrap(), target, "link was replaced");
    }

    #[test]
    fn move_into_the_files_own_folder_leaves_it_untouched() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("keep.png");
        let snapshot = write_file(&source, b"keep");

        let outcome = move_verified(&[snapshot], &dir.path().join("."));
        assert!(outcome.succeeded.is_empty());
        assert_eq!(outcome.failed.len(), 1);
        assert!(source.exists(), "the file was renamed");
        assert!(!dir.path().join("keep (2).png").exists());
    }

    #[test]
    fn a_copy_of_a_source_that_changed_is_discarded() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("source.png");
        let snapshot = write_file(&source, b"before");
        // Same size, so only the modification time tells the two apart.
        fs::write(&source, b"after!").unwrap();
        fs::File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_modified(snapshot.mtime + std::time::Duration::from_secs(10))
            .unwrap();
        let destination = dir.path().join("reserved.png");
        fs::write(&destination, b"").unwrap();

        let result = copy_into_reserved(&snapshot, &destination);
        assert!(matches!(result, Err(FileOpError::Modified(_))));
        assert!(!destination.exists());
        assert!(source.exists());
    }

    /// A platform whose Recycle Bin always fails; counts how often it is asked.
    struct FailingTrash {
        supported: bool,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl Platform for FailingTrash {
        fn is_ssd(&self, _path: &Path) -> Option<bool> {
            None
        }
        fn supports_trash(&self) -> bool {
            self.supported
        }
        fn trash(&self, _path: &Path) -> Result<(), PlatformError> {
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Err(PlatformError::Other("cannot recycle".to_owned()))
        }
        fn reveal(&self, _path: &Path) -> Result<(), PlatformError> {
            Err(PlatformError::Unsupported("reveal"))
        }
        fn open(&self, _path: &Path) -> Result<(), PlatformError> {
            Err(PlatformError::Unsupported("open"))
        }
        fn is_reparse_point(&self, _metadata: &fs::Metadata) -> bool {
            false
        }
    }

    #[test]
    fn trash_is_gated_and_never_falls_back_to_deletion() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("safe.png");
        let snapshot = write_file(&file, b"keep-me");

        for (supported, expected_calls) in [(false, 0), (true, 1)] {
            let platform = FailingTrash {
                supported,
                calls: Default::default(),
            };
            let outcome = trash_verified(std::slice::from_ref(&snapshot), &platform);
            assert!(outcome.succeeded.is_empty());
            assert_eq!(outcome.failed.len(), 1);
            assert_eq!(
                platform.calls.load(std::sync::atomic::Ordering::Relaxed),
                expected_calls
            );
            assert!(file.exists());
        }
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
