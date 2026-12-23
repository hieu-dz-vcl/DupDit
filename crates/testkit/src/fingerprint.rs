use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

/// Immutable snapshot of a single file's metadata and SHA-256 content digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFingerprint {
    pub size: u64,
    pub mtime_ns: i128,
    pub sha256: [u8; 32],
}

/// Snapshot of every regular file under a directory tree, keyed by relative path.
///
/// Used to verify the hard safety invariant that scanning never modifies user files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFingerprint {
    pub entries: BTreeMap<PathBuf, FileFingerprint>,
}

impl FolderFingerprint {
    /// Captures size, nanosecond modification time, and SHA-256 for every file under `root`.
    pub fn capture(root: &Path) -> io::Result<Self> {
        let mut entries = BTreeMap::new();
        visit(root, root, &mut entries)?;
        Ok(Self { entries })
    }

    /// Asserts that `self` and `other` have identical files, sizes, mtimes, and SHA-256 hashes.
    pub fn assert_unchanged(&self, after: &Self) {
        assert_eq!(
            self.entries, after.entries,
            "directory contents or metadata changed during read-only operation"
        );
    }
}

fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, FileFingerprint>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            visit(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            let mtime = meta.modified()?;
            let mtime_ns = match mtime.duration_since(UNIX_EPOCH) {
                Ok(d) => i128::try_from(d.as_nanos()).unwrap_or(i128::MAX),
                Err(e) => -i128::try_from(e.duration().as_nanos()).unwrap_or(i128::MAX),
            };
            let sha256 = sha256_file(&path)?;
            out.insert(
                rel,
                FileFingerprint {
                    size: meta.len(),
                    mtime_ns,
                    sha256,
                },
            );
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    Ok(out)
}
