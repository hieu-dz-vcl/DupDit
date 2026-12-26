//! End-to-end read-only scan command: decode, hash, group, and optionally export CSV.

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use dupdit_core::cache::CachedFile;
use dupdit_core::config::ScanConfig;
use dupdit_core::decode::{MemoryBudget, decode_file};
use dupdit_core::exact::find_exact_groups;
use dupdit_core::export::write_groups_csv;
use dupdit_core::group::build_groups;
use dupdit_core::hash::{dhash64, dhash256};
use dupdit_core::platform::default_platform;
use dupdit_core::types::{FileId, FileInfo, SkippedFile, append_skipped_log};
use dupdit_core::validation::validate_config;
use dupdit_core::walk::walk_roots;

pub fn run(args: &[String]) -> ExitCode {
    let (roots, csv_path) = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            eprintln!("Cách dùng: dupdit scan <thư_mục...> [--csv <file.csv>]");
            return ExitCode::FAILURE;
        }
    };

    let config = ScanConfig::new(roots);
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

    for (index, file) in walked.files.iter().enumerate() {
        match decode_file(&file.path, &budget) {
            Ok(decoded) => {
                if decoded.width.min(decoded.height) < config.min_short_side {
                    skipped.push(SkippedFile {
                        path: file.path.clone(),
                        reason: format!("short side below minimum ({} px)", config.min_short_side),
                    });
                    continue;
                }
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
                cached.push(CachedFile {
                    info,
                    dhash64: dhash64(&decoded.gray256),
                    dhash256: dhash256(&decoded.gray256),
                    gray256: decoded.gray256,
                    full_hash: exact_hashes.get(&file.path).copied(),
                });
            }
            Err(error) => skipped.push(SkippedFile {
                path: file.path.clone(),
                reason: format!("decode error: {error}"),
            }),
        }
    }

    if let Err(error) = append_skipped_log(&PathBuf::from("skipped.txt"), &skipped) {
        eprintln!("Không ghi được skipped.txt: {error}");
    }

    let groups = build_groups(&cached, &config);
    let files: HashMap<_, _> = cached
        .iter()
        .map(|file| (file.info.id, file.info.clone()))
        .collect();

    if let Some(path) = csv_path {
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

fn parse_args(args: &[String]) -> Result<(Vec<PathBuf>, Option<PathBuf>), String> {
    let mut roots = Vec::new();
    let mut csv_path = None;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--csv" {
            index += 1;
            let value = args.get(index).ok_or("--csv cần đường dẫn file xuất")?;
            if csv_path.replace(PathBuf::from(value)).is_some() {
                return Err("Chỉ được chỉ định --csv một lần".to_owned());
            }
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
    Ok((roots, csv_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "dupdit-cli-scan-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn scan_preserves_source_file_contents_and_modification_time() {
        let directory = TestDirectory::new();
        let source = directory.0.join("sample.png");
        let image = image::RgbImage::from_fn(512, 512, |x, y| {
            let mut value = (u64::from(x) << 32) | u64::from(y);
            value = value
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(0xBF58_476D_1CE4_E5B9);
            value ^= value >> 30;
            value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            value ^= value >> 27;
            image::Rgb([
                (value & 0xFF) as u8,
                ((value >> 16) & 0xFF) as u8,
                ((value >> 32) & 0xFF) as u8,
            ])
        });
        image.save(&source).unwrap();

        let original_contents = std::fs::read(&source).unwrap();
        let original_modified = std::fs::metadata(&source).unwrap().modified().unwrap();
        let csv = directory.0.join("results.csv");
        let args = vec![
            directory.0.to_string_lossy().into_owned(),
            "--csv".to_owned(),
            csv.to_string_lossy().into_owned(),
        ];

        assert_eq!(run(&args), ExitCode::SUCCESS);
        let metadata = std::fs::metadata(&source).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), original_contents);
        assert_eq!(metadata.modified().unwrap(), original_modified);
        assert!(csv.is_file());
    }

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
        let (roots, csv) = parse_args(&args).unwrap();

        assert_eq!(roots, vec![root.clone()]);
        assert_eq!(csv, Some(root.join("result.csv")));
        std::fs::remove_dir_all(root).unwrap();
    }
}
