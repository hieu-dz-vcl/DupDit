use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use walkdir::WalkDir;

use crate::config::ScanConfig;
use crate::platform::Platform;
use crate::types::SkippedFile;

/// Metadata collected for a candidate image during directory traversal.
///
/// The file has NOT been opened for reading yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalkedFile {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: SystemTime,
    pub ext: String,
}

/// Output of traversing one or more root directories.
#[derive(Debug, Default)]
pub struct WalkResult {
    pub files: Vec<WalkedFile>,
    pub skipped: Vec<SkippedFile>,
}

/// Canonicalizes roots and removes duplicates and roots nested inside another root.
///
/// Preserves the relative order of the surviving roots as much as possible after
/// sorting by component depth so parents always eliminate nested children.
fn deduplicate_roots(
    roots: &[PathBuf],
    platform: &dyn Platform,
    skipped: &mut Vec<SkippedFile>,
) -> Vec<PathBuf> {
    let mut resolved: Vec<(usize, PathBuf)> = Vec::new();
    for root in roots {
        let normalized = platform.normalize_path(root);
        let canonical = match fs::canonicalize(&normalized) {
            Ok(p) => p,
            Err(err) => {
                skipped.push(SkippedFile {
                    path: root.clone(),
                    reason: format!("cannot access root: {err}"),
                });
                continue;
            }
        };
        let depth = canonical.components().count();
        resolved.push((depth, canonical));
    }

    // Check shallowest paths first so parents are kept before nested children.
    resolved.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut unique: Vec<PathBuf> = Vec::new();
    for (_, candidate) in resolved {
        if unique
            .iter()
            .any(|existing| candidate.starts_with(existing))
        {
            continue;
        }
        unique.push(candidate);
    }
    unique
}

/// Walks all configured root directories read-only and returns candidate image files.
///
/// - Filters by `cfg.extensions`, `cfg.min_bytes`, and `cfg.excluded_dirs` (case-insensitive).
/// - Never follows symlinks or Windows junctions/reparse points.
/// - Deduplicates overlapping/nested root directories so each file appears at most once.
/// - Interleaves results round-robin across roots so duplicates in separate roots meet early.
pub fn walk_roots(cfg: &ScanConfig, platform: &dyn Platform) -> WalkResult {
    let mut result = WalkResult::default();
    let roots = deduplicate_roots(&cfg.roots, platform, &mut result.skipped);
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut per_root: Vec<Vec<WalkedFile>> = Vec::with_capacity(roots.len());

    for root in roots {
        let mut files_in_root: Vec<WalkedFile> = Vec::new();
        let walker = WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                // Never exclude the explicitly chosen root directory itself.
                if entry.depth() == 0 {
                    return true;
                }
                // On failure keep the entry: the traversal loop below hits the
                // same error and records it in `skipped` instead of losing it silently.
                let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                    return true;
                };
                if platform.is_reparse_point(&meta) {
                    return false;
                }
                if meta.is_dir()
                    && let Some(name) = entry.file_name().to_str()
                    && cfg.is_excluded_dir(name)
                {
                    return false;
                }
                true
            });

        for item in walker {
            let entry = match item {
                Ok(e) => e,
                Err(err) => {
                    let path = err
                        .path()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| root.clone());
                    result.skipped.push(SkippedFile {
                        path,
                        reason: format!("walk error: {err}"),
                    });
                    continue;
                }
            };

            let path = entry.path();
            let meta = match fs::symlink_metadata(path) {
                Ok(m) => m,
                Err(err) => {
                    result.skipped.push(SkippedFile {
                        path: path.to_path_buf(),
                        reason: format!("metadata error: {err}"),
                    });
                    continue;
                }
            };

            if platform.is_reparse_point(&meta) || !meta.is_file() {
                continue;
            }

            let Some(ext_os) = path.extension() else {
                continue;
            };
            let ext = ext_os.to_string_lossy().to_ascii_lowercase();
            if !cfg.allows_extension(&ext) {
                continue;
            }

            let size = meta.len();
            if size < cfg.min_bytes {
                continue;
            }
            // ADR-018: never open files above the size limit; report them instead.
            if size > cfg.max_file_bytes {
                result.skipped.push(SkippedFile {
                    path: path.to_path_buf(),
                    reason: format!(
                        "dung lượng {size} byte vượt giới hạn {} byte",
                        cfg.max_file_bytes
                    ),
                });
                continue;
            }

            let mtime = match meta.modified() {
                Ok(t) => t,
                Err(err) => {
                    result.skipped.push(SkippedFile {
                        path: path.to_path_buf(),
                        reason: format!("cannot read modification time: {err}"),
                    });
                    continue;
                }
            };

            let owned = path.to_path_buf();
            if !seen_paths.insert(owned.clone()) {
                continue;
            }

            files_in_root.push(WalkedFile {
                path: owned,
                size,
                mtime,
                ext,
            });
        }

        // Deterministic per-root order (helps HDD sequential reads and reproducible tests).
        files_in_root.sort_by(|a, b| a.path.cmp(&b.path));
        if !files_in_root.is_empty() {
            per_root.push(files_in_root);
        }
    }

    // Round-robin interleave across roots so cross-root duplicates encounter each other early.
    let total: usize = per_root.iter().map(Vec::len).sum();
    result.files.reserve(total);
    let max_len = per_root.iter().map(Vec::len).max().unwrap_or(0);
    for idx in 0..max_len {
        for root_files in &per_root {
            if let Some(file) = root_files.get(idx) {
                result.files.push(file.clone());
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::Write;

    use tempfile::TempDir;

    use super::*;
    use crate::platform::default_platform;

    fn write_bytes(path: &Path, len: usize, fill: u8) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut f = File::create(path).unwrap();
        f.write_all(&vec![fill; len]).unwrap();
    }

    #[test]
    fn filters_extensions_min_bytes_and_excluded_dirs() {
        let dir = TempDir::new().unwrap();
        let min = 1024;
        write_bytes(&dir.path().join("ok.jpg"), 2048, 1);
        write_bytes(&dir.path().join("ok_upper.PNG"), 2048, 2);
        write_bytes(&dir.path().join("too_small.jpg"), 512, 3);
        write_bytes(&dir.path().join("ignore.txt"), 4096, 4);
        write_bytes(&dir.path().join("Cache/cached.jpg"), 2048, 5);
        write_bytes(&dir.path().join("node_modules/pkg.png"), 2048, 6);
        write_bytes(&dir.path().join("sub/good.webp"), 2048, 7);

        let mut cfg = ScanConfig::new(vec![dir.path().to_path_buf()]);
        cfg.min_bytes = min;
        let res = walk_roots(&cfg, default_platform().as_ref());

        let mut names: Vec<_> = res
            .files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["good.webp", "ok.jpg", "ok_upper.PNG"]);
    }

    #[test]
    fn files_over_the_size_limit_are_skipped_with_a_reason_and_files_at_the_limit_are_kept() {
        let dir = TempDir::new().unwrap();
        write_bytes(&dir.path().join("under.jpg"), 4095, 1);
        write_bytes(&dir.path().join("at_limit.jpg"), 4096, 2);
        write_bytes(&dir.path().join("over_limit.jpg"), 4097, 3);
        // Not an image extension: never reported, however large it is.
        write_bytes(&dir.path().join("huge.txt"), 9000, 4);

        let mut cfg = ScanConfig::new(vec![dir.path().to_path_buf()]);
        cfg.min_bytes = 1024;
        cfg.max_file_bytes = 4096;
        let res = walk_roots(&cfg, default_platform().as_ref());

        let mut names: Vec<_> = res
            .files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["at_limit.jpg", "under.jpg"]);

        assert_eq!(res.skipped.len(), 1);
        assert_eq!(res.skipped[0].path.file_name().unwrap(), "over_limit.jpg");
        assert!(res.skipped[0].reason.contains("4097"));
        assert!(res.skipped[0].reason.contains("4096"));
    }

    #[test]
    fn default_limit_is_200_mib_and_a_sparse_file_just_above_it_is_skipped() {
        let dir = TempDir::new().unwrap();
        let limit = ScanConfig::new(vec![]).max_file_bytes;
        assert_eq!(limit, 200 * 1024 * 1024);

        // Sparse files: no real 200 MiB of data is written.
        let at_limit = File::create(dir.path().join("at.png")).unwrap();
        at_limit.set_len(limit).unwrap();
        let over_limit = File::create(dir.path().join("over.png")).unwrap();
        over_limit.set_len(limit + 1).unwrap();

        let cfg = ScanConfig::new(vec![dir.path().to_path_buf()]);
        let res = walk_roots(&cfg, default_platform().as_ref());
        assert_eq!(res.files.len(), 1);
        assert_eq!(res.files[0].path.file_name().unwrap(), "at.png");
        assert_eq!(res.skipped.len(), 1);
        assert_eq!(res.skipped[0].path.file_name().unwrap(), "over.png");
    }

    #[test]
    fn nested_and_duplicate_roots_are_walked_once() {
        let dir = TempDir::new().unwrap();
        let sub = dir.path().join("nested");
        write_bytes(&dir.path().join("root.jpg"), 12_000, 1);
        write_bytes(&sub.join("inner.jpg"), 12_000, 2);

        let cfg = ScanConfig::new(vec![sub.clone(), dir.path().to_path_buf(), sub]);
        let res = walk_roots(&cfg, default_platform().as_ref());
        assert_eq!(res.files.len(), 2);
    }

    #[test]
    fn interleaves_files_round_robin_across_roots() {
        let a = TempDir::new().unwrap();
        let b = TempDir::new().unwrap();
        write_bytes(&a.path().join("a1.jpg"), 12_000, 1);
        write_bytes(&a.path().join("a2.jpg"), 12_000, 2);
        write_bytes(&b.path().join("b1.jpg"), 12_000, 3);
        write_bytes(&b.path().join("b2.jpg"), 12_000, 4);

        let cfg = ScanConfig::new(vec![a.path().to_path_buf(), b.path().to_path_buf()]);
        let res = walk_roots(&cfg, default_platform().as_ref());
        let names: Vec<_> = res
            .files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 4);
        // Either [a1, b1, a2, b2] or [b1, a1, b2, a2] depending on temp dir sort order.
        let same_first_two_root = names[0].starts_with('a') == names[1].starts_with('a');
        assert!(
            !same_first_two_root,
            "expected round-robin interleaving, got {names:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let real = dir.path().join("real.jpg");
        let outside_img = outside.path().join("outside.jpg");
        write_bytes(&real, 12_000, 1);
        write_bytes(&outside_img, 12_000, 2);
        symlink(&outside_img, dir.path().join("link_file.jpg")).unwrap();
        symlink(outside.path(), dir.path().join("link_dir")).unwrap();

        let cfg = ScanConfig::new(vec![dir.path().to_path_buf()]);
        let res = walk_roots(&cfg, default_platform().as_ref());
        assert_eq!(res.files.len(), 1);
        assert_eq!(res.files[0].path.file_name().unwrap(), "real.jpg");
    }

    #[test]
    fn handles_unicode_and_special_characters_in_filenames() {
        let dir = TempDir::new().unwrap();
        let special = "ảnh mẫu 'nháy đơn' \"nháy kép\" & ký hiệu.jpg";
        // Quotes are invalid on Windows, so keep the unit test portable.
        let name = if cfg!(windows) {
            "ảnh mẫu 'nháy đơn' & ký hiệu.jpg"
        } else {
            special
        };
        write_bytes(&dir.path().join(name), 12_000, 9);

        let cfg = ScanConfig::new(vec![dir.path().to_path_buf()]);
        let res = walk_roots(&cfg, default_platform().as_ref());
        assert_eq!(res.files.len(), 1);
        assert_eq!(
            res.files[0].path.file_name().unwrap().to_string_lossy(),
            name
        );
    }

    #[test]
    fn records_missing_root_as_skipped_without_failing() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("does-not-exist");
        write_bytes(&dir.path().join("ok.jpg"), 12_000, 1);

        let cfg = ScanConfig::new(vec![missing, dir.path().to_path_buf()]);
        let res = walk_roots(&cfg, default_platform().as_ref());
        assert_eq!(res.files.len(), 1);
        assert_eq!(res.skipped.len(), 1);
    }
}
