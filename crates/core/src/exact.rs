use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::types::SkippedFile;
use crate::walk::WalkedFile;

const HASH_BUF_SIZE: usize = 64 * 1024;

/// A group of files with identical size and full BLAKE3 content hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExactGroup {
    pub hash: [u8; 32],
    pub members: Vec<WalkedFile>,
}

/// Output of exact byte-for-byte duplicate detection.
#[derive(Debug, Default)]
pub struct ExactResult {
    pub groups: Vec<ExactGroup>,
    pub skipped: Vec<SkippedFile>,
    pub cancelled: bool,
}

/// Streams a file read-only and returns its 256-bit BLAKE3 digest.
pub fn blake3_file(path: &Path) -> io::Result<[u8; 32]> {
    blake3_file_with_control(path, || true)
        .map(|hash| hash.expect("uncontrolled hash cannot cancel"))
}

fn blake3_file_with_control<F>(
    path: &Path,
    mut should_continue: F,
) -> io::Result<Option<[u8; 32]>>
where
    F: FnMut() -> bool,
{
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; HASH_BUF_SIZE];
    loop {
        if !should_continue() {
            return Ok(None);
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(Some(*hasher.finalize().as_bytes()))
}

/// Groups byte-identical files by bucketing on file size first, then hashing
/// only buckets with at least 2 files using BLAKE3.
pub fn find_exact_groups(files: &[WalkedFile]) -> ExactResult {
    find_exact_groups_with_control(files, || true)
}

/// Finds exact duplicates while allowing the caller to pause or cancel
/// between files and read chunks.
pub fn find_exact_groups_with_control<F>(
    files: &[WalkedFile],
    mut should_continue: F,
) -> ExactResult
where
    F: FnMut() -> bool,
{
    let mut by_size: HashMap<u64, Vec<&WalkedFile>> = HashMap::new();
    for file in files {
        if !should_continue() {
            return ExactResult {
                cancelled: true,
                ..ExactResult::default()
            };
        }
        by_size.entry(file.size).or_default().push(file);
    }

    let mut result = ExactResult::default();
    let mut by_hash: HashMap<(u64, [u8; 32]), Vec<WalkedFile>> = HashMap::new();

    for (size, bucket) in by_size {
        if bucket.len() < 2 {
            continue;
        }
        for file in bucket {
            if !should_continue() {
                result.cancelled = true;
                return result;
            }
            match blake3_file_with_control(&file.path, &mut should_continue) {
                Ok(Some(digest)) => {
                    by_hash
                        .entry((size, digest))
                        .or_default()
                        .push(file.clone());
                }
                Ok(None) => {
                    result.cancelled = true;
                    return result;
                }
                Err(err) => {
                    result.skipped.push(SkippedFile {
                        path: file.path.clone(),
                        reason: format!("hash read error: {err}"),
                    });
                }
            }
        }
    }

    for ((_, hash), mut members) in by_hash {
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|a, b| a.mtime.cmp(&b.mtime).then_with(|| a.path.cmp(&b.path)));
        result.groups.push(ExactGroup { hash, members });
    }

    result.groups.sort_by(|a, b| {
        let pa = a.members.first().map(|m| &m.path);
        let pb = b.members.first().map(|m| &m.path);
        pa.cmp(&pb)
    });

    result
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::SystemTime;

    use tempfile::TempDir;

    use super::*;

    fn walked(path: PathBuf) -> WalkedFile {
        let meta = fs::metadata(&path).unwrap();
        WalkedFile {
            ext: path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase(),
            size: meta.len(),
            mtime: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            path,
        }
    }

    #[test]
    fn groups_byte_identical_files_and_ignores_same_size_different_content() {
        let dir = TempDir::new().unwrap();
        let a1 = dir.path().join("ảnh gốc.png");
        let a2 = dir.path().join("bản sao '1' & copy.png");
        let same_size_diff = dir.path().join("khác nội dung.png");
        let unique_size = dir.path().join("riêng biệt.png");

        fs::write(&a1, vec![42u8; 16_384]).unwrap();
        fs::write(&a2, vec![42u8; 16_384]).unwrap();
        fs::write(&same_size_diff, vec![99u8; 16_384]).unwrap();
        fs::write(&unique_size, vec![7u8; 20_000]).unwrap();

        let files = vec![
            walked(a1.clone()),
            walked(a2.clone()),
            walked(same_size_diff),
            walked(unique_size),
        ];
        let res = find_exact_groups(&files);

        assert!(res.skipped.is_empty());
        assert_eq!(res.groups.len(), 1);
        assert_eq!(res.groups[0].members.len(), 2);
        let mut paths: Vec<_> = res.groups[0]
            .members
            .iter()
            .map(|m| m.path.clone())
            .collect();
        paths.sort();
        let mut expected = vec![a1, a2];
        expected.sort();
        assert_eq!(paths, expected);
    }

    #[test]
    fn exact_hashing_stops_when_control_callback_cancels() {
        let dir = TempDir::new().unwrap();
        let mut files = Vec::new();
        for index in 0..8 {
            let path = dir.path().join(format!("same-size-{index}.bin"));
            fs::write(&path, vec![index as u8; 256 * 1024]).unwrap();
            files.push(walked(path));
        }

        let mut checks = 0;
        let result = find_exact_groups_with_control(&files, || {
            checks += 1;
            checks < 5
        });

        assert!(result.cancelled);
        assert!(result.groups.is_empty());
    }

    #[test]
    fn skips_missing_file_in_size_collision_bucket() {
        let dir = TempDir::new().unwrap();
        let a = dir.path().join("a.jpg");
        let b = dir.path().join("b.jpg");
        let gone = dir.path().join("gone.jpg");

        fs::write(&a, vec![1u8; 12_000]).unwrap();
        fs::write(&b, vec![1u8; 12_000]).unwrap();
        fs::write(&gone, vec![1u8; 12_000]).unwrap();

        let files = vec![walked(a), walked(b), walked(gone.clone())];
        fs::remove_file(&gone).unwrap();

        let res = find_exact_groups(&files);
        assert_eq!(res.groups.len(), 1);
        assert_eq!(res.groups[0].members.len(), 2);
        assert_eq!(res.skipped.len(), 1);
        assert_eq!(res.skipped[0].path, gone);
    }
}
