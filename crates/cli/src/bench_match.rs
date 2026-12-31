//! Pairwise labeled-corpus evaluator for the production pHash → SSIM pipeline.
use dupdit_core::config::ScanConfig;
use dupdit_core::version_match::find_version_groups;
use dupdit_core::walk::WalkedFile;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const IMAGE_HEADERS: &[&str] = &[
    "image_id",
    "relative_path",
    "sha256",
    "width",
    "height",
    "format",
    "source_project_id",
    "source_image_id",
    "variant_family",
    "split",
];
const PAIR_HEADERS: &[&str] = &[
    "pair_id",
    "left_image_id",
    "right_image_id",
    "label",
    "case_family",
    "split",
    "annotation_note",
];
const LABELS: &[&str] = &["positive", "hard_negative", "easy_negative", "uncertain"];
const SPLITS: &[&str] = &["development", "validation", "test"];

#[derive(Debug)]
struct ImageRow {
    file: WalkedFile,
    split: String,
    source: String,
}
#[derive(Debug)]
struct PairRow {
    id: String,
    left: String,
    right: String,
    label: String,
    split: String,
}
struct PairResult {
    pair: PairRow,
    candidate: bool,
    matched: bool,
    exact: bool,
    ssim: u64,
    elapsed: Duration,
}

#[derive(Default)]
struct Counts {
    tp: usize,
    fp: usize,
    fn_: usize,
    tn: usize,
}
impl Counts {
    fn add(&mut self, positive: bool, predicted: bool) {
        match (positive, predicted) {
            (true, true) => self.tp += 1,
            (false, true) => self.fp += 1,
            (true, false) => self.fn_ += 1,
            (false, false) => self.tn += 1,
        }
    }
    fn precision(&self) -> Option<f64> {
        ratio(self.tp, self.tp + self.fp)
    }
    fn recall(&self) -> Option<f64> {
        ratio(self.tp, self.tp + self.fn_)
    }
    fn f1(&self) -> Option<f64> {
        match (self.precision(), self.recall()) {
            (Some(p), Some(r)) if p + r > 0.0 => Some(2.0 * p * r / (p + r)),
            (Some(_), Some(_)) => Some(0.0),
            _ => None,
        }
    }
}
fn ratio(n: usize, d: usize) -> Option<f64> {
    if d > 0 {
        Some(n as f64 / d as f64)
    } else {
        None
    }
}

pub fn run(args: &[String]) -> ExitCode {
    match run_inner(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bench-match: {e}");
            ExitCode::FAILURE
        }
    }
}
fn run_inner(args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    let root = fs::canonicalize(&opts.root)
        .map_err(|e| format!("corpus root {}: {e}", opts.root.display()))?;
    if !root.is_dir() {
        return Err(format!(
            "corpus root không phải thư mục: {}",
            root.display()
        ));
    }
    let ib = fs::read(&opts.images).map_err(|e| format!("images CSV: {e}"))?;
    let pb = fs::read(&opts.pairs).map_err(|e| format!("pairs CSV: {e}"))?;
    let manifest = sha256_parts(&ib, &pb);
    let images = load_images(&root, parse_csv(&ib, "images.csv")?)?;
    let pairs = load_pairs(parse_csv(&pb, "pairs.csv")?, &images)?;
    if pairs.is_empty() {
        return Err("pairs CSV không có dữ liệu".into());
    }
    let mut results = Vec::with_capacity(pairs.len());
    let mut candidate_total = 0u64;
    let mut ssim_total = 0u64;
    let mut elapsed_total = Duration::ZERO;
    for pair in pairs {
        let left = &images[&pair.left].file;
        let right = &images[&pair.right].file;
        let started = Instant::now();
        let mut config = ScanConfig::new(vec![root.clone()]);
        config.cpu_threads = Some(1);
        let outcome = find_version_groups(&[left.clone(), right.clone()], &config)
            .map_err(|e| format!("pair {}: {e}", pair.id))?;
        let elapsed = started.elapsed();
        if !outcome.skipped.is_empty() {
            let why = outcome
                .skipped
                .iter()
                .map(|s| format!("{}: {}", s.path.display(), s.reason))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("pair {}: ảnh không xử lý được: {why}", pair.id));
        }
        let contains = |g: &dupdit_core::version_match::VersionGroup, p: &Path| {
            g.reference.path == p || g.members.iter().any(|m| m.image.path == p)
        };
        let matched = outcome
            .groups
            .iter()
            .any(|g| contains(g, &left.path) && contains(g, &right.path));
        candidate_total += outcome.stats.candidate_pairs;
        ssim_total += outcome.stats.ssim_comparisons;
        elapsed_total += elapsed;
        results.push(PairResult {
            pair,
            candidate: outcome.stats.candidate_pairs > 0,
            matched,
            exact: outcome.stats.exact_clusters > 0,
            ssim: outcome.stats.ssim_comparisons,
            elapsed,
        });
    }
    write_results(&opts.output, &results)?;
    report(
        &results,
        manifest,
        candidate_total,
        ssim_total,
        elapsed_total,
    );
    println!("Pair results: {}", opts.output.display());
    Ok(())
}
struct Options {
    root: PathBuf,
    images: PathBuf,
    pairs: PathBuf,
    output: PathBuf,
}
fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut map = HashMap::<&str, PathBuf>::new();
    let mut i = 0;
    while i < args.len() {
        let key = args[i].as_str();
        if !matches!(key, "--root" | "--images" | "--pairs" | "--out") {
            return Err(format!("tùy chọn không hợp lệ: {key}"));
        }
        i += 1;
        let value = args
            .get(i)
            .ok_or_else(|| format!("thiếu giá trị cho {key}"))?;
        if value.starts_with("--") || value.trim().is_empty() {
            return Err(format!("giá trị không hợp lệ cho {key}"));
        }
        if map.insert(key, PathBuf::from(value)).is_some() {
            return Err(format!("tùy chọn bị lặp: {key}"));
        }
        i += 1;
    }
    let take = |k: &'static str| {
        map.get(k)
            .cloned()
            .ok_or_else(|| format!("bắt buộc có {k}"))
    };
    Ok(Options {
        root: take("--root")?,
        images: take("--images")?,
        pairs: take("--pairs")?,
        output: map
            .get("--out")
            .cloned()
            .unwrap_or_else(|| "pair-results.csv".into()),
    })
}
fn load_images(
    root: &Path,
    records: Vec<Vec<String>>,
) -> Result<HashMap<String, ImageRow>, String> {
    let rows = validate_table(records, IMAGE_HEADERS, "images")?;
    let product = ScanConfig::new(Vec::new());
    let mut images = HashMap::new();
    let mut seen_paths = HashSet::new();
    let mut project_splits = HashMap::<String, String>::new();
    let mut source_splits = HashMap::<String, String>::new();
    for (line, row) in rows {
        let id = field(&row, "image_id");
        let rel = field(&row, "relative_path");
        let split = field(&row, "split");
        let project = field(&row, "source_project_id");
        let source = field(&row, "source_image_id");
        if [id, rel, split, project, source]
            .iter()
            .any(|v| v.is_empty())
        {
            return Err(format!(
                "images.csv dòng {line}: image_id, relative_path, source_project_id, source_image_id và split bắt buộc"
            ));
        }
        if !SPLITS.contains(&split) {
            return Err(format!(
                "images.csv dòng {line}: split '{split}' không hợp lệ"
            ));
        }
        for (map, key, kind) in [
            (&mut project_splits, project, "source_project_id"),
            (&mut source_splits, source, "source_image_id"),
        ] {
            if let Some(old) = map.insert(key.to_owned(), split.to_owned())
                && old != split
            {
                return Err(format!(
                    "images.csv dòng {line}: {kind} {key} xuất hiện ở nhiều split"
                ));
            }
        }
        let rp = Path::new(rel);
        if rp.is_absolute()
            || rp.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(format!(
                "images.csv dòng {line}: relative_path phải nằm trong corpus: {rel}"
            ));
        }
        let path = fs::canonicalize(root.join(rp))
            .map_err(|e| format!("images.csv dòng {line}: không tìm thấy {rel}: {e}"))?;
        if !path.starts_with(root) {
            return Err(format!(
                "images.csv dòng {line}: đường dẫn thoát corpus root: {rel}"
            ));
        }
        let md = fs::metadata(&path).map_err(|e| format!("{rel}: {e}"))?;
        if !md.is_file() {
            return Err(format!("images.csv dòng {line}: không phải file: {rel}"));
        }
        if images.contains_key(id) {
            return Err(format!("images.csv dòng {line}: image_id trùng: {id}"));
        }
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext.is_empty() {
            return Err(format!(
                "images.csv dòng {line}: file thiếu extension: {rel}"
            ));
        }
        // The matcher alone does not apply the walk's filters; a pair the product
        // would never see must not count towards its recall.
        if !product.allows_extension(&ext) {
            return Err(format!(
                "images.csv dòng {line}: sản phẩm không quét đuôi file .{ext}: {rel}"
            ));
        }
        if md.len() < product.min_bytes {
            return Err(format!(
                "images.csv dòng {line}: file nhỏ hơn min_bytes ({} byte), sản phẩm sẽ bỏ qua: {rel}",
                product.min_bytes
            ));
        }
        if !seen_paths.insert(path.clone()) {
            return Err(format!(
                "images.csv dòng {line}: hai image_id trỏ cùng một file: {rel}"
            ));
        }
        let expected = field(&row, "sha256");
        if !expected.is_empty() {
            if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!(
                    "images.csv dòng {line}: sha256 phải có 64 ký tự hex"
                ));
            }
            let actual = sha256_file(&path).map_err(|e| format!("không băm được {rel}: {e}"))?;
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(format!("images.csv dòng {line}: sha256 không khớp: {rel}"));
            }
        }
        let file = WalkedFile {
            path,
            size: md.len(),
            mtime: md.modified().map_err(|e| format!("mtime {rel}: {e}"))?,
            ext,
        };
        images.insert(
            id.to_owned(),
            ImageRow {
                file,
                split: split.into(),
                source: source.into(),
            },
        );
    }
    if images.is_empty() {
        return Err("images.csv không có dữ liệu".into());
    }
    Ok(images)
}
fn load_pairs(
    records: Vec<Vec<String>>,
    images: &HashMap<String, ImageRow>,
) -> Result<Vec<PairRow>, String> {
    let rows = validate_table(records, PAIR_HEADERS, "pairs")?;
    let mut ids = HashSet::new();
    let mut seen = HashSet::new();
    let mut pairs = Vec::new();
    for (line, row) in rows {
        let id = field(&row, "pair_id");
        let left = field(&row, "left_image_id");
        let right = field(&row, "right_image_id");
        let label = field(&row, "label");
        let split = field(&row, "split");
        if [id, left, right, label, split].iter().any(|v| v.is_empty()) {
            return Err(format!(
                "pairs.csv dòng {line}: pair_id, image IDs, label, split bắt buộc"
            ));
        }
        if !ids.insert(id.to_owned()) {
            return Err(format!("pairs.csv dòng {line}: pair_id trùng: {id}"));
        }
        if left == right {
            return Err(format!(
                "pairs.csv dòng {line}: left/right phải là hai ảnh khác nhau"
            ));
        }
        if !images.contains_key(left) || !images.contains_key(right) {
            return Err(format!(
                "pairs.csv dòng {line}: image_id không tồn tại ({left}, {right})"
            ));
        }
        let a = &images[left];
        let b = &images[right];
        if a.split != split || b.split != split {
            return Err(format!(
                "pairs.csv dòng {line}: split của pair phải trùng split của cả hai ảnh"
            ));
        }
        if label == "positive" && a.source != b.source {
            return Err(format!(
                "pairs.csv dòng {line}: positive phải cùng source_image_id"
            ));
        }
        if matches!(label, "hard_negative" | "easy_negative") && a.source == b.source {
            return Err(format!(
                "pairs.csv dòng {line}: negative phải khác source_image_id"
            ));
        }
        if !LABELS.contains(&label) {
            return Err(format!(
                "pairs.csv dòng {line}: label '{label}' không hợp lệ; dùng {}",
                LABELS.join(", ")
            ));
        }
        if !SPLITS.contains(&split) {
            return Err(format!(
                "pairs.csv dòng {line}: split '{split}' không hợp lệ; dùng {}",
                SPLITS.join(", ")
            ));
        }
        let mut k = [left.to_owned(), right.to_owned()];
        k.sort();
        if !seen.insert((split.to_owned(), k[0].clone(), k[1].clone())) {
            return Err(format!(
                "pairs.csv dòng {line}: cặp ảnh lặp trong split {split}"
            ));
        }
        pairs.push(PairRow {
            id: id.into(),
            left: left.into(),
            right: right.into(),
            label: label.into(),
            split: split.into(),
        });
    }
    Ok(pairs)
}
type ValidatedRows = Vec<(usize, HashMap<String, String>)>;

fn validate_table(
    records: Vec<Vec<String>>,
    expected: &[&str],
    name: &str,
) -> Result<ValidatedRows, String> {
    let mut it = records.into_iter();
    let header = it.next().ok_or_else(|| format!("{name}.csv rỗng"))?;
    let header: Vec<String> = header.into_iter().map(|s| s.trim().to_owned()).collect();
    let mut positions = HashMap::new();
    for (i, k) in header.iter().enumerate() {
        if positions.insert(k.as_str(), i).is_some() {
            return Err(format!("{name}.csv cột trùng: {k}"));
        }
    }
    for k in expected {
        if !positions.contains_key(k) {
            return Err(format!("{name}.csv thiếu cột: {k}"));
        }
    }
    let mut out = Vec::new();
    for (i, row) in it.enumerate() {
        let line = i + 2;
        if row.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        if row.len() != header.len() {
            return Err(format!(
                "{name}.csv dòng {line}: có {} cột, cần {}",
                row.len(),
                header.len()
            ));
        }
        out.push((
            line,
            header
                .iter()
                .enumerate()
                .map(|(i, k)| (k.clone(), row[i].trim().to_owned()))
                .collect(),
        ));
    }
    Ok(out)
}
fn field<'a>(row: &'a HashMap<String, String>, key: &str) -> &'a str {
    row.get(key).map(String::as_str).unwrap_or("")
}
fn parse_csv(bytes: &[u8], source: &str) -> Result<Vec<Vec<String>>, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|e| format!("{source}: CSV không phải UTF-8: {e}"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut after = false;
    while let Some(ch) = chars.next() {
        if quoted {
            match ch {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => {
                    quoted = false;
                    after = true;
                }
                _ => cell.push(ch),
            }
        } else if after {
            match ch {
                ',' => {
                    row.push(std::mem::take(&mut cell));
                    after = false;
                }
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                    after = false;
                }
                '\r' if chars.peek() == Some(&'\n') => {
                    chars.next();
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                    after = false;
                }
                ' ' | '\t' => {}
                _ => return Err(format!("{source}: ký tự thừa sau quote: {ch:?}")),
            }
        } else {
            match ch {
                '"' if cell.is_empty() => quoted = true,
                '"' => return Err(format!("{source}: dấu quote sai vị trí")),
                ',' => row.push(std::mem::take(&mut cell)),
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                '\r' if chars.peek() == Some(&'\n') => {
                    chars.next();
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                _ => cell.push(ch),
            }
        }
    }
    if quoted {
        return Err(format!("{source}: CSV kết thúc khi quote chưa đóng"));
    }
    if after || !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    Ok(rows)
}
fn write_results(path: &Path, results: &[PairResult]) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("không tạo output {} (không ghi đè): {e}", path.display()))?;
    writeln!(
        f,
        "pair_id,split,label,candidate,final_match,exact_cluster,ssim_comparisons,elapsed_ms"
    )
    .map_err(io_error)?;
    for r in results {
        writeln!(
            f,
            "{},{},{},{},{},{},{},{:.3}",
            csv_escape(&r.pair.id),
            csv_escape(&r.pair.split),
            csv_escape(&r.pair.label),
            u8::from(r.candidate),
            u8::from(r.matched),
            u8::from(r.exact),
            r.ssim,
            r.elapsed.as_secs_f64() * 1000.0
        )
        .map_err(io_error)?;
    }
    f.flush().map_err(io_error)
}
fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.into()
    }
}
fn report(results: &[PairResult], manifest: String, candidates: u64, ssim: u64, elapsed: Duration) {
    println!("DupDit benchmark pHash → SSIM; giữ nguyên threshold mặc định");
    println!("Manifest SHA-256 (images.csv nối pairs.csv): {manifest}");
    println!(
        "Pairs: {}; candidate pairs: {candidates}; SSIM comparisons: {ssim}",
        results.len()
    );
    println!(
        "Matcher time: {:.3}s; mean latency: {:.3}ms",
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1000.0 / results.len() as f64
    );
    let mut lat: Vec<f64> = results
        .iter()
        .map(|r| r.elapsed.as_secs_f64() * 1000.0)
        .collect();
    lat.sort_by(f64::total_cmp);
    println!(
        "Pair latency p50/p95: {:.3}/{:.3}ms",
        percentile(&lat, 0.50),
        percentile(&lat, 0.95)
    );
    println!(
        "Peak RSS: {}",
        peak_rss().map_or_else(
            || "n/a trên nền tảng này".into(),
            |v| format!("{:.2} MiB", v as f64 / 1048576.0)
        )
    );
    for split in SPLITS {
        let rows: Vec<&PairResult> = results
            .iter()
            .filter(|r| r.pair.split == *split && r.pair.label != "uncertain")
            .collect();
        if rows.is_empty() {
            continue;
        }
        let mut c = Counts::default();
        let (mut pos, mut candidate_hits, mut candidate_count) = (0, 0, 0);
        let mut image_ids = HashSet::new();
        let (mut hn, mut hfp) = (0, 0);
        let (mut en, mut efp) = (0, 0);
        for r in &rows {
            let positive = r.pair.label == "positive";
            c.add(positive, r.matched);
            candidate_count += usize::from(r.candidate);
            image_ids.insert(r.pair.left.as_str());
            image_ids.insert(r.pair.right.as_str());
            if positive {
                pos += 1;
                candidate_hits += usize::from(r.candidate);
            }
            if r.pair.label == "hard_negative" {
                hn += 1;
                hfp += usize::from(r.matched);
            }
            if r.pair.label == "easy_negative" {
                en += 1;
                efp += usize::from(r.matched);
            }
        }
        println!(
            "\n[{split}] TP={} FP={} FN={} TN={}",
            c.tp, c.fp, c.fn_, c.tn
        );
        metric("precision", c.precision());
        metric("final recall", c.recall());
        metric("F1", c.f1());
        metric("candidate recall", ratio(candidate_hits, pos));
        metric(
            "candidate pairs/image",
            ratio(candidate_count, image_ids.len()),
        );
        metric("hard-negative FPR", ratio(hfp, hn));
        metric("easy-negative FPR", ratio(efp, en));
    }
    println!(
        "\nExact-byte fast-path pairs: {} (không tính là pHash candidate hit)",
        results.iter().filter(|r| r.exact).count()
    );
    println!(
        "Uncertain bị loại khỏi metrics; pairwise metrics không thay thế kiểm tra grouping nhiều ảnh."
    );
}
fn metric(name: &str, v: Option<f64>) {
    match v {
        Some(x) => println!("{name}: {:.4} ({:.2}%)", x, x * 100.0),
        None => println!("{name}: n/a"),
    }
}
fn percentile(v: &[f64], q: f64) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v[((v.len() as f64 * q).ceil() as usize)
            .saturating_sub(1)
            .min(v.len() - 1)]
    }
}
#[cfg(target_os = "linux")]
fn peak_rss() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let k = s.lines().find_map(|l| {
        l.strip_prefix("VmHWM:")?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    })?;
    Some(k.saturating_mul(1024))
}
#[cfg(not(target_os = "linux"))]
fn peak_rss() -> Option<u64> {
    None
}
fn sha256_parts(a: &[u8], b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update((a.len() as u64).to_le_bytes());
    h.update(a);
    h.update((b.len() as u64).to_le_bytes());
    h.update(b);
    hex_digest(&h.finalize())
}
fn sha256_file(path: &Path) -> io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex_digest(&h.finalize()))
}
fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn io_error(e: io::Error) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn benchmark_report_does_not_overwrite_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("existing.csv");
        fs::write(&output, "preserve me").unwrap();

        let error = write_results(&output, &[]).unwrap_err();
        assert!(error.contains("không ghi đè"));
        assert_eq!(fs::read_to_string(output).unwrap(), "preserve me");
    }

    #[test]
    fn csv_supports_quotes_commas_and_newlines() {
        assert_eq!(
            parse_csv(b"a,b\r\n1,\"two, \"\"quoted\"\"\nlines\"\r\n", "test").unwrap(),
            vec![vec!["a", "b"], vec!["1", "two, \"quoted\"\nlines"]]
        );
    }
    #[test]
    fn csv_rejects_malformed_quotes() {
        assert!(parse_csv(b"a,b\n1,\"broken", "x").is_err());
        assert!(parse_csv(b"a,b\n1,ab\"cd", "x").is_err());
    }
    #[test]
    fn precision_recall_f1_and_negative_counts() {
        let mut c = Counts::default();
        c.add(true, true);
        c.add(true, false);
        c.add(false, true);
        c.add(false, false);
        assert_eq!((c.tp, c.fp, c.fn_, c.tn), (1, 1, 1, 1));
        assert_eq!(c.precision(), Some(0.5));
        assert_eq!(c.recall(), Some(0.5));
        assert_eq!(c.f1(), Some(0.5));
    }
    #[test]
    fn percentile_is_nearest_rank() {
        assert_eq!(percentile(&[1., 2., 3., 4.], 0.5), 2.);
        assert_eq!(percentile(&[1., 2., 3., 4.], 0.95), 4.);
    }
    #[test]
    fn args_require_inputs_and_reject_duplicates() {
        assert!(parse_args(&[]).is_err());
        assert!(
            parse_args(&[
                "--root".into(),
                "x".into(),
                "--root".into(),
                "y".into(),
                "--images".into(),
                "i".into(),
                "--pairs".into(),
                "p".into()
            ])
            .is_err()
        );
    }
    #[test]
    fn required_columns_and_row_width_are_checked() {
        let t = parse_csv(b"image_id,relative_path\nx,a.png\n", "images").unwrap();
        assert!(
            validate_table(t, IMAGE_HEADERS, "images")
                .unwrap_err()
                .contains("sha256")
        );
    }

    fn fixture_images() -> HashMap<String, ImageRow> {
        use std::time::SystemTime;
        [("a", "source-a"), ("b", "source-b")]
            .into_iter()
            .map(|(id, source)| {
                (
                    id.to_owned(),
                    ImageRow {
                        file: WalkedFile {
                            path: PathBuf::from(format!("{id}.png")),
                            size: 100,
                            mtime: SystemTime::UNIX_EPOCH,
                            ext: "png".into(),
                        },
                        split: "development".into(),
                        source: source.into(),
                    },
                )
            })
            .collect()
    }

    fn pair_records(label: &str, split: &str) -> Vec<Vec<String>> {
        parse_csv(
            format!(
                "pair_id,left_image_id,right_image_id,label,case_family,split,annotation_note\np1,a,b,{label},fixture,{split},"
            )
            .as_bytes(),
            "pairs",
        )
        .unwrap()
    }

    #[test]
    fn pair_validation_rejects_positive_pairs_from_different_sources() {
        assert!(
            load_pairs(pair_records("positive", "development"), &fixture_images())
                .unwrap_err()
                .contains("positive phải cùng source_image_id")
        );
    }

    #[test]
    fn pair_validation_rejects_split_mismatch_and_negative_same_source() {
        let mut images = fixture_images();
        images.get_mut("b").unwrap().source = "source-a".into();
        assert!(
            load_pairs(pair_records("hard_negative", "development"), &images)
                .unwrap_err()
                .contains("negative")
        );
        assert!(
            load_pairs(pair_records("uncertain", "test"), &fixture_images())
                .unwrap_err()
                .contains("split")
        );
    }

    fn image_records(rows: &[(&str, &str)]) -> Vec<Vec<String>> {
        let mut csv = IMAGE_HEADERS.join(",") + "\n";
        for (id, rel) in rows {
            csv += &format!("{id},{rel},,,,,project-a,source-a,original,development\n");
        }
        parse_csv(csv.as_bytes(), "images").unwrap()
    }

    fn corpus(name: &str, bytes: usize) -> PathBuf {
        let root = std::env::temp_dir().join(format!("dupdit-bench-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.png"), vec![0u8; bytes]).unwrap();
        fs::canonicalize(root).unwrap()
    }

    #[test]
    fn image_validation_rejects_files_the_product_scan_would_not_see() {
        let root = corpus("small", 100);
        let error = load_images(&root, image_records(&[("a", "a.png")])).unwrap_err();
        assert!(error.contains("min_bytes"), "{error}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn image_validation_rejects_two_ids_for_one_file() {
        let root = corpus("twice", 20 * 1024);
        let error =
            load_images(&root, image_records(&[("a", "a.png"), ("b", "./a.png")])).unwrap_err();
        assert!(error.contains("cùng một file"), "{error}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn image_validation_rejects_parent_path_traversal() {
        let csv = format!(
            "{}\na,../outside.png,,,,,project-a,source-a,original,development\n",
            IMAGE_HEADERS.join(",")
        );
        let records = parse_csv(csv.as_bytes(), "images").unwrap();
        assert!(
            load_images(Path::new("."), records)
                .unwrap_err()
                .contains("relative_path")
        );
    }
}
