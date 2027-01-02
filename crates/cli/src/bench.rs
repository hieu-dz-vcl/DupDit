use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use dupdit_core::config::ScanConfig;
use dupdit_core::platform::Platform;
use dupdit_core::version_match::{MatchPhase, find_version_groups_with_control};
use dupdit_core::walk::walk_roots;

#[derive(Default)]
struct PhaseTimings {
    current: Option<(MatchPhase, Instant)>,
    clustering: Duration,
    hashing: Duration,
    verifying: Duration,
}

impl PhaseTimings {
    fn record(&mut self, phase: MatchPhase, now: Instant) {
        if let Some((prev, started)) = self.current {
            if prev == phase {
                return;
            }
            self.add(prev, now.saturating_duration_since(started));
        }
        self.current = Some((phase, now));
    }

    fn finish(&mut self, now: Instant) {
        if let Some((prev, started)) = self.current.take() {
            self.add(prev, now.saturating_duration_since(started));
        }
    }

    fn add(&mut self, phase: MatchPhase, elapsed: Duration) {
        match phase {
            MatchPhase::Clustering => self.clustering += elapsed,
            MatchPhase::Hashing => self.hashing += elapsed,
            MatchPhase::Verifying => self.verifying += elapsed,
        }
    }
}

/// Measures the read-only ADR-020 scan pipeline (walk, pHash clustering/hashing, SSIM verify).
pub fn run_benchmark(config: &ScanConfig, platform: &dyn Platform) -> ExitCode {
    let total_started = Instant::now();

    let walk_started = Instant::now();
    let walked = walk_roots(config, platform);
    let walk_elapsed = walk_started.elapsed();

    let total_bytes = walked
        .files
        .iter()
        .fold(0_u64, |sum, file| sum.saturating_add(file.size));

    let cancel = AtomicBool::new(false);
    let timings = Mutex::new(PhaseTimings::default());
    let progress = |phase: MatchPhase, _done: usize, _total: usize| {
        if let Ok(mut guard) = timings.lock() {
            guard.record(phase, Instant::now());
        }
    };

    let match_started = Instant::now();
    let outcome = match find_version_groups_with_control(&walked.files, config, &cancel, &progress)
    {
        Ok(Some(outcome)) => outcome,
        Ok(None) => {
            eprintln!("Benchmark đã bị hủy.");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("Lỗi cấu hình benchmark: {error}");
            return ExitCode::FAILURE;
        }
    };
    let match_elapsed = match_started.elapsed();

    let phase_timings = match timings.into_inner() {
        Ok(mut inner) => {
            inner.finish(Instant::now());
            inner
        }
        Err(poisoned) => {
            let mut inner = poisoned.into_inner();
            inner.finish(Instant::now());
            inner
        }
    };

    for skipped in walked.skipped.iter().chain(outcome.skipped.iter()) {
        eprintln!("Bỏ qua: {} ({})", skipped.path.display(), skipped.reason);
    }

    let skipped_count = walked.skipped.len() + outcome.skipped.len();
    let stats = &outcome.stats;

    println!("DupDit benchmark (ADR-020 pHash + SSIM) — chỉ đọc, không thay đổi file nguồn");
    println!("File ứng viên sau walk:     {}", walked.files.len());
    println!("File đưa vào matcher:       {}", stats.input_files);
    println!("Tổng dung lượng:            {}", format_bytes(total_bytes));
    println!("Cụm byte-identical:         {}", stats.exact_clusters);
    println!("Decode Pass 1 (pHash):      {}", stats.pass1_decodes);
    println!("Cache hits (SQLite):        {}", stats.cache_hits);
    println!("Cặp ứng viên pHash:         {}", stats.candidate_pairs);
    println!("Phép so sánh SSIM:          {}", stats.ssim_comparisons);
    println!("Decode Pass 2 (SSIM):       {}", stats.pass2_decodes);
    println!("Nhóm phiên bản tìm được:    {}", outcome.groups.len());
    println!("Mục bị bỏ qua/lỗi đọc:      {skipped_count}");
    println!();
    println!(
        "Duyệt thư mục (walk):       {}",
        format_duration(walk_elapsed)
    );
    println!(
        "Clustering (exact):         {}",
        format_duration(phase_timings.clustering)
    );
    println!(
        "Hashing (decode + pHash):   {}",
        format_duration(phase_timings.hashing)
    );
    println!(
        "Verifying (SSIM + group):   {}",
        format_duration(phase_timings.verifying)
    );
    println!(
        "Tổng matcher ADR-020:       {}",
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

    ExitCode::SUCCESS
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
