//! End-to-end read-only scan command using the unified pHash + SSIM pipeline (ADR-020).

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use dupdit_core::config::ScanConfig;
use dupdit_core::platform::{default_platform, without_verbatim_prefix};
use dupdit_core::types::append_skipped_log;
use dupdit_core::validation::validate_config;
use dupdit_core::version_match::{MatchReason, VersionGroup, find_version_groups};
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

    // Checked up front: a scan can take hours, too long to find this out afterwards.
    if let Some(path) = &csv_path
        && let Err(message) = check_csv_target(path)
    {
        eprintln!("Không xuất được CSV {}: {message}", path.display());
        return ExitCode::FAILURE;
    }

    let started = Instant::now();
    let platform = default_platform();
    let walked = walk_roots(&config, platform.as_ref());
    let mut skipped = walked.skipped;

    let outcome = match find_version_groups(&walked.files, &config) {
        Ok(outcome) => outcome,
        Err(error) => {
            eprintln!("Lỗi khi quét: {error}");
            return ExitCode::FAILURE;
        }
    };
    skipped.extend(outcome.skipped);

    if let Err(error) = append_skipped_log(&PathBuf::from("skipped.txt"), &skipped) {
        eprintln!("Không ghi được skipped.txt: {error}");
    }

    // A failed export still prints the results below.
    let mut status = ExitCode::SUCCESS;
    if let Some(path) = csv_path {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|file| write_version_groups_csv(file, &outcome.groups))
        {
            Ok(()) => println!("Đã xuất CSV: {}", path.display()),
            Err(error) => {
                eprintln!("Không xuất được CSV {}: {error}", path.display());
                status = ExitCode::FAILURE;
            }
        }
    }

    let duplicate_count: usize = outcome.groups.iter().map(VersionGroup::len).sum();
    let reclaimable: u64 = outcome
        .groups
        .iter()
        .map(|group| {
            group
                .members
                .iter()
                .fold(0u64, |sum, member| sum.saturating_add(member.image.size))
        })
        .sum();

    println!(
        "Đã duyệt {} file; decode pass 1: {} ảnh; exact clusters: {}.",
        outcome.stats.input_files, outcome.stats.pass1_decodes, outcome.stats.exact_clusters
    );
    println!(
        "Ứng viên pHash: {} cặp; kiểm chứng SSIM: {} cặp; decode pass 2: {}.",
        outcome.stats.candidate_pairs, outcome.stats.ssim_comparisons, outcome.stats.pass2_decodes
    );
    println!(
        "Tìm thấy {} nhóm phiên bản ({} file).",
        outcome.groups.len(),
        duplicate_count
    );
    println!("Dung lượng có thể thu hồi: {} byte.", reclaimable);
    println!(
        "Bỏ qua {} mục; thời gian: {:.2}s.",
        skipped.len(),
        started.elapsed().as_secs_f64()
    );

    for (index, group) in outcome.groups.iter().enumerate() {
        println!("\nNhóm {} ({} ảnh):", index + 1, group.len());
        println!(
            "  [tham chiếu] {}×{} | {} byte | {}",
            group.reference.width,
            group.reference.height,
            group.reference.size,
            shown(&group.reference.path)
        );
        for member in &group.members {
            let reason = match member.reason {
                MatchReason::ByteIdentical => "byte_identical".to_owned(),
                MatchReason::PhashSsim {
                    phash_distance,
                    ssim,
                } => format!("phash={phash_distance}, ssim={ssim:.4}"),
            };
            println!(
                "  [{reason}] {}×{} | {} byte | {}",
                member.image.width,
                member.image.height,
                member.image.size,
                shown(&member.image.path)
            );
        }
    }
    for item in skipped {
        eprintln!(
            "Bỏ qua: {} ({})",
            shown(&item.path),
            without_verbatim_prefix(&item.reason)
        );
    }

    // Source paths are strictly read-only. CSV uses create_new so an existing file is never overwritten.
    status
}

fn check_csv_target(path: &std::path::Path) -> Result<(), &'static str> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Err("file đã tồn tại, không ghi đè");
    }
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    if parent.is_some_and(|dir| !dir.is_dir()) {
        return Err("thư mục chứa file không tồn tại");
    }
    Ok(())
}

fn write_version_groups_csv<W: Write>(mut writer: W, groups: &[VersionGroup]) -> io::Result<()> {
    writeln!(
        writer,
        "group_id,role,reason,phash_distance,ssim,width,height,size_bytes,path"
    )?;
    for (index, group) in groups.iter().enumerate() {
        let group_id = index + 1;
        writeln!(
            writer,
            "{group_id},reference,reference,,,{},{},{},{}",
            group.reference.width,
            group.reference.height,
            group.reference.size,
            csv_escape(&shown(&group.reference.path))
        )?;
        for member in &group.members {
            match member.reason {
                MatchReason::ByteIdentical => writeln!(
                    writer,
                    "{group_id},member,byte_identical,,,{},{},{},{}",
                    member.image.width,
                    member.image.height,
                    member.image.size,
                    csv_escape(&shown(&member.image.path))
                )?,
                MatchReason::PhashSsim {
                    phash_distance,
                    ssim,
                } => writeln!(
                    writer,
                    "{group_id},member,phash_ssim,{phash_distance},{ssim:.6},{},{},{},{}",
                    member.image.width,
                    member.image.height,
                    member.image.size,
                    csv_escape(&shown(&member.image.path))
                )?,
            }
        }
    }
    Ok(())
}

fn shown(path: &std::path::Path) -> String {
    without_verbatim_prefix(&path.to_string_lossy())
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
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

    fn sample_image() -> image::RgbImage {
        image::RgbImage::from_fn(512, 512, |x, y| {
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
        })
    }

    #[test]
    fn scan_preserves_source_file_contents_and_modification_time() {
        let directory = TestDirectory::new();
        let source = directory.0.join("sample.png");
        sample_image().save(&source).unwrap();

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
    fn unusable_csv_target_is_rejected_before_scanning() {
        let directory = TestDirectory::new();
        let existing = directory.0.join("results.csv");
        std::fs::write(&existing, "keep").unwrap();

        assert!(check_csv_target(&existing).is_err());
        assert!(check_csv_target(&directory.0.join("missing").join("a.csv")).is_err());
        assert!(check_csv_target(&directory.0.join("new.csv")).is_ok());
        assert!(check_csv_target(std::path::Path::new("new-in-cwd.csv")).is_ok());
    }

    #[test]
    fn scan_does_not_overwrite_existing_csv() {
        let directory = TestDirectory::new();
        sample_image().save(directory.0.join("sample.png")).unwrap();
        let csv = directory.0.join("existing.csv");
        std::fs::write(&csv, "keep existing contents").unwrap();
        let args = vec![
            directory.0.to_string_lossy().into_owned(),
            "--csv".to_owned(),
            csv.to_string_lossy().into_owned(),
        ];

        assert_eq!(run(&args), ExitCode::FAILURE);
        assert_eq!(
            std::fs::read_to_string(csv).unwrap(),
            "keep existing contents"
        );
    }

    #[test]
    fn scan_exports_csv_for_matched_versions_via_phash_ssim() {
        let directory = TestDirectory::new();
        let source = directory.0.join("original.png");
        let copy = directory.0.join("copy.png");
        let image = sample_image();
        image.save(&source).unwrap();
        std::fs::copy(&source, &copy).unwrap();

        let csv = directory.0.join("groups.csv");
        let args = vec![
            directory.0.to_string_lossy().into_owned(),
            "--csv".to_owned(),
            csv.to_string_lossy().into_owned(),
        ];

        assert_eq!(run(&args), ExitCode::SUCCESS);
        let contents = std::fs::read_to_string(&csv).unwrap();
        assert!(contents.contains("group_id,role,reason,phash_distance,ssim"));
        assert!(contents.contains("reference"));
        assert!(contents.contains("byte_identical"));
    }

    #[test]
    fn csv_escape_quotes_special_characters() {
        assert_eq!(csv_escape("plain.png"), "plain.png");
        assert_eq!(csv_escape("a,b.png"), "\"a,b.png\"");
        assert_eq!(csv_escape("a\"b.png"), "\"a\"\"b.png\"");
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
