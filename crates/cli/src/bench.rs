use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use dupdit_core::config::ScanConfig;
use dupdit_core::decode::{MemoryBudget, decode_file};
use dupdit_core::exact::find_exact_groups;
use dupdit_core::hash::{dhash64, dhash256, phash64};
use dupdit_core::matcher::count_candidate_pairs_from_fingerprints;
use dupdit_core::platform::Platform;
use dupdit_core::walk::walk_roots;

const READ_BUFFER_SIZE: usize = 64 * 1024;

/// Measures the main read-only scan stages without retaining decoded images.
///
/// Decode and dHash timings are accumulated separately per file so the
/// benchmark's memory use remains bounded by one decoder result plus hashes.
pub fn run_benchmark(config: &ScanConfig, platform: &dyn Platform) -> ExitCode {
    let total_started = Instant::now();

    let walk_started = Instant::now();
    let walked = walk_roots(config, platform);
    let walk_elapsed = walk_started.elapsed();

    let total_bytes = walked
        .files
        .iter()
        .fold(0_u64, |sum, file| sum.saturating_add(file.size));

    let read_started = Instant::now();
    let mut bytes_read = 0_u64;
    let mut read_errors = Vec::new();
    for file in &walked.files {
        match read_file_bytes(&file.path) {
            Ok(bytes) => bytes_read = bytes_read.saturating_add(bytes),
            Err(error) => read_errors.push((file.path.clone(), error.to_string())),
        }
    }
    let read_elapsed = read_started.elapsed();

    let exact_started = Instant::now();
    let exact = find_exact_groups(&walked.files);
    let exact_elapsed = exact_started.elapsed();

    let budget = MemoryBudget::new(config.mem_budget_bytes);
    let mut hashes = Vec::with_capacity(walked.files.len());
    let mut phashes = Vec::with_capacity(walked.files.len());
    let mut hashes256_count = 0usize;
    let mut decoded_count = 0usize;
    let mut short_images = 0usize;
    let mut decode_errors = Vec::new();
    let mut decode_elapsed = Duration::ZERO;
    let mut hash_elapsed = Duration::ZERO;

    for file in &walked.files {
        let decode_started = Instant::now();
        let decoded = decode_file(&file.path, &budget);
        decode_elapsed += decode_started.elapsed();

        match decoded {
            Ok(decoded) => {
                if decoded.width.min(decoded.height) < config.min_short_side {
                    short_images += 1;
                    continue;
                }

                let hash_started = Instant::now();
                hashes.push(dhash64(&decoded.gray256));
                phashes.push(phash64(&decoded.gray256));
                let _hash256 = dhash256(&decoded.gray256);
                hashes256_count += 1;
                hash_elapsed += hash_started.elapsed();
                decoded_count += 1;
            }
            Err(error) => decode_errors.push((file.path.clone(), error.to_string())),
        }
    }

    let match_started = Instant::now();
    let candidate_pair_count =
        count_candidate_pairs_from_fingerprints(&hashes, &phashes, config.max_dist)
            .unwrap_or_default();
    let match_elapsed = match_started.elapsed();

    for skipped in &walked.skipped {
        eprintln!("Bỏ qua: {} ({})", skipped.path.display(), skipped.reason);
    }
    for skipped in &exact.skipped {
        eprintln!("Bỏ qua: {} ({})", skipped.path.display(), skipped.reason);
    }
    for (path, reason) in read_errors.iter().chain(decode_errors.iter()) {
        eprintln!("Bỏ qua: {} ({reason})", path.display());
    }

    let skipped_count = walked.skipped.len()
        + exact.skipped.len()
        + read_errors.len()
        + decode_errors.len()
        + short_images;

    println!("DupDit benchmark — chỉ đọc, không thay đổi file nguồn");
    println!("File ứng viên:              {}", walked.files.len());
    println!("Tổng dung lượng:            {}", format_bytes(total_bytes));
    println!("Byte đọc ở lượt đo riêng:   {}", format_bytes(bytes_read));
    println!("Nhóm trùng tuyệt đối:       {}", exact.groups.len());
    println!("Ảnh giải mã và hash:        {decoded_count}");
    println!("dHash256 đã tính:           {hashes256_count}");
    println!("Ảnh dưới cạnh ngắn tối thiểu: {short_images}");
    println!("Cặp ứng viên dHash64 OR pHash64: {}", candidate_pair_count);
    println!("Mục bị bỏ qua/lỗi đọc:      {skipped_count}");
    println!();
    println!(
        "Duyệt thư mục:              {}",
        format_duration(walk_elapsed)
    );
    println!(
        "Đọc tuần tự:                {}",
        format_duration(read_elapsed)
    );
    println!(
        "Hash file exact:            {}",
        format_duration(exact_elapsed)
    );
    println!(
        "Giải mã ảnh:                {}",
        format_duration(decode_elapsed)
    );
    println!(
        "Tính dHash64 + dHash256:    {}",
        format_duration(hash_elapsed)
    );
    println!(
        "Tìm ứng viên:               {}",
        format_duration(match_elapsed)
    );
    println!(
        "Peak RSS:                   {}",
        peak_rss().map_or_else(
            || "không khả dụng trên nền tảng này".to_owned(),
            format_bytes,
        )
    );
    println!(
        "Tổng thời gian:             {}",
        format_duration(total_started.elapsed())
    );
    println!(
        "Lưu ý: cặp dHash64 OR pHash64 là ứng viên; vẫn phải qua xác minh dHash256 + block + tỷ lệ theo SPEC §5.5."
    );

    ExitCode::SUCCESS
}

fn read_file_bytes(path: &std::path::Path) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let mut buffer = [0_u8; READ_BUFFER_SIZE];
    let mut total = 0_u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            return Ok(total);
        }
        total = total.saturating_add(count as u64);
    }
}

#[cfg(target_os = "linux")]
fn peak_rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kib = status.lines().find_map(|line| {
        let value = line.strip_prefix("VmHWM:")?.split_whitespace().next()?;
        value.parse::<u64>().ok()
    })?;
    Some(kib.saturating_mul(1024))
}

#[cfg(not(target_os = "linux"))]
fn peak_rss() -> Option<u64> {
    None
}

fn format_duration(duration: Duration) -> String {
    if duration.as_secs() > 0 {
        format!("{:.2} giây", duration.as_secs_f64())
    } else {
        format!("{:.1} ms", duration.as_secs_f64() * 1_000.0)
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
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
