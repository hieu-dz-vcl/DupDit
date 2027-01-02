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
    /// True when traversal stopped early because the caller cancelled it.
    pub cancelled: bool,
}

/// Canonicalizes roots and removes duplicates and roots nested inside another root.
///
/// A nested root below an excluded folder is kept: the outer walk never reaches it,
/// and the user chose it explicitly.
///
/// Preserves the relative order of the surviving roots as much as possible after
/// sorting by component depth so parents always eliminate nested children.
fn deduplicate_roots(
    cfg: &ScanConfig,
    platform: &dyn Platform,
    skipped: &mut Vec<SkippedFile>,
) -> Vec<PathBuf> {
    let mut resolved: Vec<(usize, PathBuf)> = Vec::new();
    for root in &cfg.roots {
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
        let reached_by = |outer: &PathBuf| {
            candidate.strip_prefix(outer).is_ok_and(|rest| {
                !rest.components().any(|part| {
                    part.as_os_str()
                        .to_str()
                        .is_some_and(|name| cfg.is_excluded_dir(name))
                })
            })
        };
        if unique.iter().any(reached_by) {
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
    walk_roots_with_control(cfg, platform, || true)
}

/// Walks roots while periodically asking the caller whether traversal should continue.
/// The callback runs between directory entries and during result interleaving.
pub fn walk_roots_with_control<F>(
    cfg: &ScanConfig,
    platform: &dyn Platform,
    mut should_continue: F,
) -> WalkResult
where
    F: FnMut() -> bool,
{
    let mut result = WalkResult::default();
    let roots = deduplicate_roots(cfg, platform, &mut result.skipped);
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut per_root: Vec<Vec<WalkedFile>> = Vec::with_capacity(roots.len());

    for root in roots {
        if !should_continue() {
            result.cancelled = true;
            break;
        }
        let mut files_in_root: Vec<WalkedFile> = Vec::new();
        let walker = WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                // Never exclude the explicitly chosen root directory itself.
                if entry.depth() == 0 {
                    return true;
                }
                let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                    // Keep the entry so WalkDir reports the metadata error below.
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
            if !should_continue() {
                result.cancelled = true;
                break;
            }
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
            if size > crate::config::MAX_IMAGE_FILE_BYTES {
                result.skipped.push(SkippedFile {
                    path: path.to_path_buf(),
                    reason: format!(
                        "file size {size} bytes exceeds the 200 MiB limit ({} bytes)",
                        crate::config::MAX_IMAGE_FILE_BYTES
                    ),
                });
                continue;
            }
            if size < cfg.min_bytes {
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
        if result.cancelled {
            break;
        }
        files_in_root.sort_by(|a, b| a.path.cmp(&b.path));
        if !files_in_root.is_empty() {
            per_root.push(files_in_root);
        }
    }

    // Round-robin interleave across roots so cross-root duplicates encounter each other early.
    let total: usize = per_root.iter().map(Vec::len).sum();
    result.files.reserve(total);
    let max_len = per_root.iter().map(Vec::len).max().unwrap_or(0);
    'interleave: for idx in 0..max_len {
        if !should_continue() {
            result.cancelled = true;
            break;
        }
        for root_files in &per_root {
            if !should_continue() {
                result.cancelled = true;
                break 'interleave;
            }
            if let Some(file) = root_files.get(idx) {
                result.files.push(file.clone());
            }
        }
    }

    result
}

#[cfg(test)]
mod nested_root_tests {
    use super::*;
    use crate::platform::default_platform;

    #[test]
    fn chosen_root_inside_an_excluded_folder_is_still_scanned() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("temp").join("photos");
        fs::create_dir_all(&inner).unwrap();
        fs::write(dir.path().join("outer.jpg"), vec![1u8; 12_000]).unwrap();
        fs::write(inner.join("inner.jpg"), vec![2u8; 12_000]).unwrap();

        let cfg = ScanConfig::new(vec![dir.path().to_path_buf(), inner]);
        let result = walk_roots(&cfg, default_platform().as_ref());

        let mut names: Vec<_> = result
            .files
            .iter()
            .filter_map(|file| file.path.file_name()?.to_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["inner.jpg", "outer.jpg"]);
    }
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
    fn enforces_the_hard_200_mib_boundary_before_hashing() {
        use std::fs::OpenOptions;
        let dir = TempDir::new().unwrap();
        let at_limit = dir.path().join("at-limit.jpg");
        let over_limit = dir.path().join("over-limit.jpg");
        File::create(&at_limit)
            .unwrap()
            .set_len(crate::config::MAX_IMAGE_FILE_BYTES)
            .unwrap();
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&over_limit)
            .unwrap()
            .set_len(crate::config::MAX_IMAGE_FILE_BYTES + 1)
            .unwrap();
        let cfg = ScanConfig::new(vec![dir.path().to_path_buf()]);
        let result = walk_roots(&cfg, default_platform().as_ref());
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].path, fs::canonicalize(&at_limit).unwrap());
        assert_eq!(result.skipped.len(), 1);
        assert_eq!(
            result.skipped[0].path,
            fs::canonicalize(&over_limit).unwrap()
        );
        assert!(result.skipped[0].reason.contains("200 MiB"));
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
    fn traversal_stops_when_control_callback_cancels() {
        let dir = TempDir::new().unwrap();
        for index in 0..20 {
            write_bytes(
                &dir.path().join(format!("image-{index}.jpg")),
                12_000,
                index as u8,
            );
        }

        let cfg = ScanConfig::new(vec![dir.path().to_path_buf()]);
        let mut checks = 0;
        let result = walk_roots_with_control(&cfg, default_platform().as_ref(), || {
            checks += 1;
            checks < 5
        });

        assert!(result.cancelled);
        assert!(checks >= 5);
        assert!(result.files.len() < 20);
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
