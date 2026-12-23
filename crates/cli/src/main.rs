use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use dupdit_core::config::ScanConfig;
use dupdit_core::exact::find_exact_groups;
use dupdit_core::platform::default_platform;
use dupdit_core::walk::walk_roots;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("dupdit {}", env!("CARGO_PKG_VERSION"));
        eprintln!("Cách dùng: dupdit exact <thư_mục...>");
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "exact" => {
            if args.len() < 2 {
                eprintln!("Thiếu đường dẫn thư mục. Cách dùng: dupdit exact <thư_mục...>");
                return ExitCode::FAILURE;
            }
            let roots: Vec<PathBuf> = args[1..].iter().map(PathBuf::from).collect();
            let cfg = ScanConfig::new(roots);
            let platform = default_platform();
            let walked = walk_roots(&cfg, platform.as_ref());
            println!(
                "Đã duyệt {} file ứng viên ({} bị bỏ qua).",
                walked.files.len(),
                walked.skipped.len()
            );
            let exact = find_exact_groups(&walked.files);
            println!("Tìm thấy {} nhóm giống hệt từng byte:", exact.groups.len());
            for (i, group) in exact.groups.iter().enumerate() {
                println!("  Nhóm {} ({} file):", i + 1, group.members.len());
                for m in &group.members {
                    println!("    [{}] {}", m.size, m.path.display());
                }
            }
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("Lệnh không hợp lệ: {other}");
            eprintln!("Lệnh hỗ trợ hiện tại: exact");
            ExitCode::FAILURE
        }
    }
}
