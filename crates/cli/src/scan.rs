//! End-to-end read-only scan command: decode, hash, group, and optionally export CSV.

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use dupdit_core::cache::{Cache, CacheInput, CachedFile};
use dupdit_core::config::ScanConfig;
use dupdit_core::decode::{MemoryBudget, decode_file};
use dupdit_core::exact::find_exact_groups;
use dupdit_core::export::write_groups_csv;
use dupdit_core::group::build_groups;
use dupdit_core::hash::{dhash64, dhash256};
use dupdit_core::platform::default_platform;
use dupdit_core::types::{FileId, FileInfo, SkippedFile};
use dupdit_core::validation::validate_config;
use dupdit_core::walk::walk_roots;

struct ScanArgs {
    roots: Vec<PathBuf>,
    csv_path: Option<PathBuf>,
    min_bytes: u64,
    max_dist: u32,
    cache_path: Option<PathBuf>,
}

pub fn run(args: &[String]) -> ExitCode {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            eprintln!(
                "Cách dùng: dupdit scan <thư_mục...> [--csv <file.csv>] [--min-bytes <byte>] [--max-dist <0-64>] [--cache <cache.sqlite>]"
            );
            return ExitCode::FAILURE;
        }
    };

    let mut config = ScanConfig::new(parsed.roots);
    config.min_bytes = parsed.min_bytes;
    config.max_dist = parsed.max_dist;
    config.cache_path = parsed.cache_path.clone();
    if let Err(issues) = validate_config(&config) {
        for issue in issues {
            eprintln!("Cấu hình không hợp lệ ({}): {}", issue.field, issue.message);
        }
        return ExitCode::FAILURE;
    }

    let started = Instant::now();
    let platform = default_platform();
    let walked = walk_roots(&config, platform.as_ref());
    let exact = find_exact_groups(&walked.files);

    // Only files in same-size buckets need a whole-file digest. Reuse the exact
    // scanner's result instead of hashing every image a second time.
    let mut exact_hashes = HashMap::new();
    for group in &exact.groups {
        for member in &group.members {
            exact_hashes.insert(member.path.clone(), group.hash);
        }
    }

    let budget = MemoryBudget::new(config.mem_budget_bytes);
    let mut cached = Vec::new();
    let mut skipped = walked.skipped;
    skipped.extend(exact.skipped);
    let mut cache = match &config.cache_path {
        Some(path) => match Cache::open(path) {
            Ok(cache) => Some(cache),
            Err(error) => {
                eprintln!("Không mở được cache {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let mut cache_batch = Vec::new();

    for (index, file) in walked.files.iter().enumerate() {
        let decoded = cache
            .as_mut()
            .and_then(|cache| {
                cache
                    .get(&file.path, file.size, file.mtime)
                    .ok()
                    .flatten()
                    .map(|mut cached| {
                        cached.info.id = FileId(index as u64 + 1);
                        cached
                    })
            })
            .map(|cached| (None, Some(cached)))
            .unwrap_or_else(|| match decode_file(&file.path, &budget) {
                Ok(decoded) => {
                    if decoded.width.min(decoded.height) < config.min_short_side {
                        (
                            Some(SkippedFile {
                                path: file.path.clone(),
                                reason: format!(
                                    "short side below minimum ({} px)",
                                    config.min_short_side
                                ),
                            }),
                            None,
                        )
                    } else {
                        let info = FileInfo {
                            id: FileId(index as u64 + 1),
                            path: file.path.clone(),
                            size: file.size,
                            mtime: file.mtime,
                            width: decoded.width,
                            height: decoded.height,
                            has_exif: decoded.has_exif,
                            ext: file.ext.clone(),
                        };
                        let cached_file = CachedFile {
                            info,
                            dhash64: dhash64(&decoded.gray256),
                            dhash256: dhash256(&decoded.gray256),
                            gray256: decoded.gray256.clone(),
                            full_hash: exact_hashes.get(&file.path).copied(),
                        };
                        let mut input = CacheInput::new(
                            cached_file.info.path.clone(),
                            cached_file.info.size,
                            cached_file.info.mtime,
                            cached_file.info.ext.clone(),
                            dupdit_core::decode::Decoded {
                                width: cached_file.info.width,
                                height: cached_file.info.height,
                                orientation: decoded.orientation,
                                has_exif: cached_file.info.has_exif,
                                gray256: decoded.gray256,
                            },
                        );
                        if let Some(full_hash) = cached_file.full_hash {
                            input = input.with_full_hash(full_hash);
                        }
                        cache_batch.push(input);
                        (None, Some(cached_file))
                    }
                }
                Err(error) => (
                    Some(SkippedFile {
                        path: file.path.clone(),
                        reason: format!("decode error: {error}"),
                    }),
                    None,
                ),
            });

        if let (Some(item), _) = &decoded {
            skipped.push(item.clone());
            if let Some(cache) = cache.as_mut()
                && let Err(error) = cache.record_skipped(&item.path, &item.reason)
            {
                eprintln!("Không ghi mục bỏ qua vào cache: {error}");
            }
        }
        if let (_, Some(cached_file)) = decoded {
            cached.push(cached_file);
        }
        if cache_batch.len() >= 50
            && let Some(cache) = cache.as_mut()
        {
            if let Err(error) = cache.store_batched(&cache_batch) {
                eprintln!("Không ghi lô cache: {error}");
            }
            cache_batch.clear();
        }
    }

    if let Some(cache) = cache.as_mut() {
        if !cache_batch.is_empty()
            && let Err(error) = cache.store_batched(&cache_batch)
        {
            eprintln!("Không ghi lô cache cuối: {error}");
        }
        if let Some(output) = config
            .cache_path
            .as_deref()
            .and_then(|path| path.parent())
            .map(|parent| parent.join("skipped.txt"))
            && !output.exists()
            && let Err(error) = cache.write_skipped_txt(&output)
        {
            eprintln!("Không ghi {}: {error}", output.display());
        }
    }

    let groups = build_groups(&cached, &config);
    let files: HashMap<_, _> = cached
        .iter()
        .map(|file| (file.info.id, file.info.clone()))
        .collect();

    if let Some(path) = parsed.csv_path {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|file| write_groups_csv(file, &groups, &files))
        {
            Ok(()) => println!("Đã xuất CSV: {}", path.display()),
            Err(error) => {
                eprintln!("Không xuất được CSV {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        }
    }

    let duplicate_count: usize = groups.iter().map(|group| group.members.len()).sum();
    let reclaimable: u64 = groups
        .iter()
        .map(|group| {
            group.members.iter().skip(1).fold(0u64, |sum, member| {
                sum.saturating_add(files.get(&member.file).map_or(0, |info| info.size))
            })
        })
        .sum();

    println!(
        "Đã duyệt {} file; giải mã {} ảnh.",
        walked.files.len(),
        cached.len()
    );
    println!(
        "Tìm thấy {} nhóm trùng ({} file).",
        groups.len(),
        duplicate_count
    );
    println!("Dung lượng có thể thu hồi: {} byte.", reclaimable);
    println!(
        "Bỏ qua {} mục; thời gian: {:.2}s.",
        skipped.len(),
        started.elapsed().as_secs_f64()
    );

    for (index, group) in groups.iter().enumerate() {
        println!("\nNhóm {} ({} ảnh):", index + 1, group.members.len());
        for member in &group.members {
            if let Some(info) = files.get(&member.file) {
                println!(
                    "  {}×{} | {} byte | {}",
                    info.width,
                    info.height,
                    info.size,
                    info.path.display()
                );
            }
        }
    }
    for item in skipped {
        eprintln!("Bỏ qua: {} ({})", item.path.display(), item.reason);
    }

    // Source paths are strictly read-only. CSV uses create_new so an existing file is never overwritten.
    ExitCode::SUCCESS
}

fn parse_args(args: &[String]) -> Result<ScanArgs, String> {
    let mut roots = Vec::new();
    let mut csv_path = None;
    let mut min_bytes = None;
    let mut max_dist = None;
    let mut cache_path = None;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--csv" {
            index += 1;
            let value = args.get(index).ok_or("--csv cần đường dẫn file xuất")?;
            if csv_path.replace(PathBuf::from(value)).is_some() {
                return Err("Chỉ được chỉ định --csv một lần".to_owned());
            }
        } else if args[index] == "--min-bytes" {
            index += 1;
            let value = args.get(index).ok_or("--min-bytes cần một số byte")?;
            if min_bytes.is_some() {
                return Err("Chỉ được chỉ định --min-bytes một lần".to_owned());
            }
            min_bytes = Some(
                value
                    .parse()
                    .map_err(|_| "--min-bytes phải là số byte không âm".to_owned())?,
            );
        } else if args[index] == "--max-dist" {
            index += 1;
            let value = args.get(index).ok_or("--max-dist cần một số")?;
            if max_dist.is_some() {
                return Err("Chỉ được chỉ định --max-dist một lần".to_owned());
            }
            let parsed = value
                .parse()
                .map_err(|_| "--max-dist phải là số từ 0 đến 64".to_owned())?;
            if parsed > 64 {
                return Err("--max-dist phải là số từ 0 đến 64".to_owned());
            }
            max_dist = Some(parsed);
        } else if args[index] == "--cache" {
            if cache_path.is_some() {
                return Err("Chỉ được chỉ định --cache một lần".to_owned());
            }
            if let Some(value) = args.get(index + 1)
                && !value.starts_with('-')
            {
                cache_path = Some(PathBuf::from(value));
                index += 1;
            } else {
                cache_path = Some(PathBuf::from("dupdit-cache.sqlite"));
            }
        } else if let Some(value) = args[index].strip_prefix("--cache=") {
            if cache_path.is_some() {
                return Err("Chỉ được chỉ định --cache một lần".to_owned());
            }
            if value.is_empty() {
                return Err("--cache cần đường dẫn file cache".to_owned());
            }
            cache_path = Some(PathBuf::from(value));
        } else if let Some(value) = args[index].strip_prefix("--min-bytes=") {
            if min_bytes.is_some() {
                return Err("Chỉ được chỉ định --min-bytes một lần".to_owned());
            }
            min_bytes = Some(
                value
                    .parse()
                    .map_err(|_| "--min-bytes phải là số byte không âm".to_owned())?,
            );
        } else if let Some(value) = args[index].strip_prefix("--max-dist=") {
            if max_dist.is_some() {
                return Err("Chỉ được chỉ định --max-dist một lần".to_owned());
            }
            let parsed = value
                .parse()
                .map_err(|_| "--max-dist phải là số từ 0 đến 64".to_owned())?;
            if parsed > 64 {
                return Err("--max-dist phải là số từ 0 đến 64".to_owned());
            }
            max_dist = Some(parsed);
        } else if args[index].starts_with('-') {
            return Err(format!("Tùy chọn không được hỗ trợ: {}", args[index]));
        } else {
            roots.push(PathBuf::from(&args[index]));
        }
        index += 1;
    }
    if roots.is_empty() {
        return Err("Thiếu ít nhất một thư mục cần quét".to_owned());
    }
    for root in &roots {
        if !root.is_dir() {
            return Err(format!(
                "Không phải thư mục hoặc không tồn tại: {}",
                root.display()
            ));
        }
    }
    Ok(ScanArgs {
        roots,
        csv_path,
        min_bytes: min_bytes.unwrap_or(dupdit_core::config::DEFAULT_MIN_BYTES),
        max_dist: max_dist.unwrap_or(dupdit_core::config::DEFAULT_MAX_DIST),
        cache_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_requires_at_least_one_existing_directory() {
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["missing-folder".to_owned()]).is_err());
    }

    #[test]
    fn parse_args_rejects_unknown_and_duplicate_options() {
        let unknown = vec!["--unknown".to_owned()];
        assert!(parse_args(&unknown).is_err());

        let duplicate = vec![
            "folder".to_owned(),
            "--csv".to_owned(),
            "one.csv".to_owned(),
            "--csv".to_owned(),
            "two.csv".to_owned(),
        ];
        assert!(parse_args(&duplicate).is_err());

        let duplicate_defaults = vec![
            "folder".to_owned(),
            "--min-bytes".to_owned(),
            "10240".to_owned(),
            "--min-bytes".to_owned(),
            "10240".to_owned(),
        ];
        assert!(parse_args(&duplicate_defaults).is_err());

        let duplicate_max_dist = vec![
            "folder".to_owned(),
            "--max-dist".to_owned(),
            "10".to_owned(),
            "--max-dist".to_owned(),
            "10".to_owned(),
        ];
        assert!(parse_args(&duplicate_max_dist).is_err());
    }

    #[test]
    fn parse_args_requires_csv_path() {
        let args = vec!["folder".to_owned(), "--csv".to_owned()];
        assert!(parse_args(&args).is_err());
    }

    #[test]
    fn parse_args_accepts_existing_directory_and_csv_destination() {
        let root = std::env::temp_dir().join(format!(
            "dupdit-cli-parse-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();

        let args = vec![
            root.to_string_lossy().into_owned(),
            "--csv".to_owned(),
            root.join("result.csv").to_string_lossy().into_owned(),
        ];
        let parsed = parse_args(&args).unwrap();

        assert_eq!(parsed.roots, vec![root.clone()]);
        assert_eq!(parsed.csv_path, Some(root.join("result.csv")));
        assert_eq!(parsed.min_bytes, dupdit_core::config::DEFAULT_MIN_BYTES);
        assert_eq!(parsed.max_dist, dupdit_core::config::DEFAULT_MAX_DIST);
        assert_eq!(parsed.cache_path, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parse_args_accepts_scan_thresholds_and_cache() {
        let root = std::env::temp_dir().join(format!(
            "dupdit-cli-options-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();

        let args = vec![
            root.to_string_lossy().into_owned(),
            "--min-bytes".to_owned(),
            "1024".to_owned(),
            "--max-dist".to_owned(),
            "8".to_owned(),
            "--cache".to_owned(),
            root.join("cache.sqlite").to_string_lossy().into_owned(),
        ];
        let parsed = parse_args(&args).unwrap();

        assert_eq!(parsed.roots, vec![root.clone()]);
        assert_eq!(parsed.min_bytes, 1024);
        assert_eq!(parsed.max_dist, 8);
        assert_eq!(parsed.cache_path, Some(root.join("cache.sqlite")));
        std::fs::remove_dir_all(root).unwrap();
    }
}
