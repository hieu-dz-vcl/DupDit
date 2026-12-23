use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use dupdit_core::config::ScanConfig;
use dupdit_core::exact::find_exact_groups;
use dupdit_core::platform::default_platform;
use dupdit_core::walk::walk_roots;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    if args.is_empty() || matches!(args[0].as_str(), "help" | "--help" | "-h") {
        print_help();
        return ExitCode::SUCCESS;
    }

    let command = args[0].as_str();
    let roots = match parse_roots(&args[1..]) {
        Ok(roots) => roots,
        Err(message) => {
            eprintln!("{message}");
            print_help();
            return ExitCode::FAILURE;
        }
    };

    let config = ScanConfig::new(roots);
    let platform = default_platform();

    match command {
        "exact" => run_exact(&config, platform.as_ref()),
        "bench" => run_benchmark(&config, platform.as_ref()),
        other => {
            eprintln!("Lệnh không hợp lệ: {other}");
            print_help();
            ExitCode::FAILURE
        }
    }
}

fn parse_roots(args: &[String]) -> Result<Vec<PathBuf>, String> {
    if args.is_empty() {
        return Err("Thiếu ít nhất một thư mục cần quét.".to_owned());
    }

    let roots: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
    for root in &roots {
        if !root.exists() {
            return Err(format!("Không tìm thấy đường dẫn: {}", root.display()));
        }
        if !root.is_dir() {
            return Err(format!("Đường dẫn không phải thư mục: {}", root.display()));
        }
    }
    Ok(roots)
}

fn run_exact(config: &ScanConfig, platform: &dyn dupdit_core::platform::Platform) -> ExitCode {
    let started = Instant::now();
    let walk_started = Instant::now();
    let walked = walk_roots(config, platform);
    let walk_elapsed = walk_started.elapsed();

    let hash_started = Instant::now();
    let exact = find_exact_groups(&walked.files);
    let hash_elapsed = hash_started.elapsed();

    let duplicate_files: usize = exact.groups.iter().map(|group| group.members.len()).sum();
    let reclaimable_bytes: u64 = exact
        .groups
        .iter()
        .map(|group| {
            group
                .members
                .iter()
                .skip(1)
                .fold(0_u64, |sum, member| sum.saturating_add(member.size))
        })
        .sum();

    println!("Đã duyệt {} file ứng viên.", walked.files.len());
    println!(
        "Tìm thấy {} nhóm giống hệt từng byte ({} file).",
        exact.groups.len(),
        duplicate_files
    );
    println!(
        "Dung lượng có thể thu hồi: {}.",
        format_bytes(reclaimable_bytes)
    );
    println!("Thời gian duyệt: {}.", format_duration(walk_elapsed));
    println!(
        "Thời gian băm và gom nhóm: {}.",
        format_duration(hash_elapsed)
    );

    for (index, group) in exact.groups.iter().enumerate() {
        println!("\\nNhóm {} ({} file):", index + 1, group.members.len());
        for member in &group.members {
            println!(
                "  [{}] {}",
                format_bytes(member.size),
                member.path.display()
            );
        }
    }

    let skipped_count = walked.skipped.len() + exact.skipped.len();
    print_skipped(&walked.skipped);
    print_skipped(&exact.skipped);
    println!(
        "\\nHoàn tất trong {}. Bỏ qua {} mục.",
        format_duration(started.elapsed()),
        skipped_count
    );

    ExitCode::SUCCESS
}

fn run_benchmark(config: &ScanConfig, platform: &dyn dupdit_core::platform::Platform) -> ExitCode {
    let total_started = Instant::now();

    let walk_started = Instant::now();
    let walked = walk_roots(config, platform);
    let walk_elapsed = walk_started.elapsed();

    let total_bytes = walked
        .files
        .iter()
        .fold(0_u64, |sum, file| sum.saturating_add(file.size));

    let hash_started = Instant::now();
    let exact = find_exact_groups(&walked.files);
    let hash_elapsed = hash_started.elapsed();

    let duplicate_groups = exact.groups.len();
    let duplicate_files: usize = exact.groups.iter().map(|group| group.members.len()).sum();
    let skipped = walked.skipped.len() + exact.skipped.len();
    print_skipped(&walked.skipped);
    print_skipped(&exact.skipped);

    println!("DupDit benchmark — không ghi hoặc thay đổi file nguồn");
    println!("File ứng viên:          {}", walked.files.len());
    println!("Tổng dung lượng:        {}", format_bytes(total_bytes));
    println!("Nhóm trùng tuyệt đối:   {duplicate_groups}");
    println!("File thuộc nhóm trùng:  {duplicate_files}");
    println!("Mục bị bỏ qua:          {skipped}");
    println!("Duyệt thư mục:          {}", format_duration(walk_elapsed));
    println!("Băm + gom nhóm:         {}", format_duration(hash_elapsed));
    println!(
        "Tổng thời gian:         {}",
        format_duration(total_started.elapsed())
    );

    if walked.files.is_empty() {
        println!("Không có ảnh ứng viên. Hãy kiểm tra định dạng và ngưỡng dung lượng tối thiểu.");
    }

    ExitCode::SUCCESS
}

fn print_skipped(files: &[dupdit_core::types::SkippedFile]) {
    for file in files {
        eprintln!("Bỏ qua: {} ({})", file.path.display(), file.reason);
    }
}

fn format_duration(duration: Duration) -> String {
    if duration.as_secs() > 0 {
        format!("{:.2} giây", duration.as_secs_f64())
    } else {
        format!("{:.1} ms", duration.as_secs_f64() * 1_000.0)
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

fn print_help() {
    println!(
        "DupDit {} — tìm ảnh trùng trên máy tính",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Cách dùng:");
    println!("  dupdit exact <thư_mục...>   Tìm file giống hệt từng byte");
    println!("  dupdit bench <thư_mục...>   Đo riêng thời gian duyệt và băm file");
    println!("  dupdit --help               Hiện hướng dẫn");
    println!();
    println!("Có thể truyền nhiều thư mục; ảnh được so sánh chéo giữa các thư mục.");
    println!("Mọi lệnh hiện tại chỉ đọc dữ liệu, không xóa, di chuyển hoặc sửa file.");
}
