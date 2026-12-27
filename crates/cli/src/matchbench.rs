//! `dupdit bench-match <corpus_dir>` and `dupdit bench-index`.
//!
//! Evaluates candidate retrieval (Stage 3) and verification (Stage 4)
//! separately on a labelled corpus (`images.csv` + `pairs.csv`, see
//! `docs/benchmark/near_duplicate_search.md`). Read-only.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

use dupdit_core::cache::CachedFile;
use dupdit_core::config::ScanConfig;
use dupdit_core::decode::{GRAY_PIXELS, MemoryBudget, decode_file};
use dupdit_core::hash::{dhash64, dhash256};
use dupdit_core::index::{
    BkTreeIndex, HashIndex, HashKind, ImageId, LinearIndex, MihIndex, fuse_pairs, self_join,
};
use dupdit_core::matcher::verify_near;
use dupdit_core::pdq::{PDQ_NEAR_DUPLICATE_MAX_DIST, PDQ_QUALITY_MIN, pdq256};
use dupdit_core::types::{FileId, FileInfo};

fn read_csv(path: &Path) -> Result<Vec<HashMap<String, String>>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().ok_or("empty csv")?.split(',').collect();
    Ok(lines
        .filter(|l| !l.is_empty())
        .map(|l| {
            header
                .iter()
                .zip(l.split(','))
                .map(|(k, v)| ((*k).to_owned(), v.to_owned()))
                .collect()
        })
        .collect())
}

/// Experimental 64-bit DCT hash approximating PR #36 (box downsample to 32×32).
fn phash64(gray: &[u8; GRAY_PIXELS]) -> u64 {
    const N: usize = 32;
    let mut small = [[0f64; N]; N];
    for (y, row) in small.iter_mut().enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            let mut s = 0u32;
            for dy in 0..8 {
                for dx in 0..8 {
                    s += u32::from(gray[(y * 8 + dy) * 256 + x * 8 + dx]);
                }
            }
            *v = f64::from(s) / 64.0;
        }
    }
    let basis = |f: usize, s: usize| {
        let scale = if f == 0 {
            (1.0 / N as f64).sqrt()
        } else {
            (2.0 / N as f64).sqrt()
        };
        scale * (std::f64::consts::PI * (2 * s + 1) as f64 * f as f64 / (2.0 * N as f64)).cos()
    };
    let mut coef = [0f64; 64];
    for fy in 0..8 {
        for fx in 0..8 {
            let mut sum = 0.0;
            for (y, row) in small.iter().enumerate() {
                for (x, v) in row.iter().enumerate() {
                    sum += v * basis(fy, y) * basis(fx, x);
                }
            }
            coef[fy * 8 + fx] = sum;
        }
    }
    let mut sorted: Vec<f64> = coef[1..].to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    coef.iter().enumerate().fold(0u64, |h, (i, v)| {
        if i != 0 && *v >= median {
            h | (1 << (63 - i))
        } else {
            h
        }
    })
}

struct Item {
    file: CachedFile,
    phash: u64,
    pdq: [u8; 32],
    quality: u8,
}

#[derive(Clone, Copy, PartialEq)]
enum Config {
    Main,
    Pr36,
    V2Hash,
}

impl Config {
    fn name(self) -> &'static str {
        match self {
            Config::Main => "main (dHash64 r10)",
            Config::Pr36 => "pr36 (dHash64 | pHash64 r10)",
            Config::V2Hash => "v2-hash (dHash64 r10 | PDQ256 r31)",
        }
    }
}

fn candidates(
    config: Config,
    items: &[Item],
    max_dist: u32,
    gate: bool,
) -> (Vec<(ImageId, ImageId)>, Duration, Duration) {
    let build = Instant::now();
    let mut d = BkTreeIndex::new(HashKind::DHash64);
    for (i, it) in items.iter().enumerate() {
        d.insert(i as ImageId, &it.file.dhash64.to_le_bytes());
    }
    let mut p = BkTreeIndex::new(HashKind::PHash64);
    let mut q = MihIndex::new(
        HashKind::Pdq256,
        MihIndex::recommended_chunks(HashKind::Pdq256, items.len()),
    );
    for (i, it) in items.iter().enumerate() {
        match config {
            Config::Pr36 => p.insert(i as ImageId, &it.phash.to_le_bytes()),
            Config::V2Hash if !gate || it.quality >= PDQ_QUALITY_MIN => {
                q.insert(i as ImageId, &it.pdq)
            }
            _ => {}
        }
    }
    let build_t = build.elapsed();
    let query = Instant::now();
    let downed: Vec<(ImageId, [u8; 8])> = items
        .iter()
        .enumerate()
        .map(|(i, it)| (i as ImageId, it.file.dhash64.to_le_bytes()))
        .collect();
    let pairs = self_join(&d, downed.iter().map(|(i, b)| (*i, &b[..])), max_dist);
    let mut all = pairs;
    match config {
        Config::Pr36 => {
            let owned: Vec<(ImageId, [u8; 8])> = items
                .iter()
                .enumerate()
                .map(|(i, it)| (i as ImageId, it.phash.to_le_bytes()))
                .collect();
            all.extend(self_join(
                &p,
                owned.iter().map(|(i, b)| (*i, &b[..])),
                max_dist,
            ));
        }
        Config::V2Hash => {
            let owned: Vec<(ImageId, [u8; 32])> = items
                .iter()
                .enumerate()
                .filter(|(_, it)| !gate || it.quality >= PDQ_QUALITY_MIN)
                .map(|(i, it)| (i as ImageId, it.pdq))
                .collect();
            all.extend(self_join(
                &q,
                owned.iter().map(|(i, b)| (*i, &b[..])),
                PDQ_NEAR_DUPLICATE_MAX_DIST,
            ));
        }
        Config::Main => {}
    }
    (fuse_pairs(all), build_t, query.elapsed())
}

pub fn run_match(args: &[String]) -> ExitCode {
    let Some(dir) = args.first().map(PathBuf::from) else {
        eprintln!("Usage: dupdit bench-match <corpus_dir>");
        return ExitCode::FAILURE;
    };
    let (images, pairs) = match (
        read_csv(&dir.join("images.csv")),
        read_csv(&dir.join("pairs.csv")),
    ) {
        (Ok(i), Ok(p)) => (i, p),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let cfg = ScanConfig::new(vec![]);
    let budget = MemoryBudget::new(cfg.mem_budget_bytes);
    let started = Instant::now();
    let mut items = Vec::new();
    let mut index_of: HashMap<String, usize> = HashMap::new();
    for row in &images {
        let path = dir.join(&row["relative_path"]);
        let Ok(decoded) = decode_file(&path, &budget) else {
            eprintln!("decode failed: {}", path.display());
            continue;
        };
        let pdq = pdq256(&decoded.gray256);
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let n = items.len();
        index_of.insert(row["image_id"].clone(), n);
        items.push(Item {
            phash: phash64(&decoded.gray256),
            pdq: pdq.hash,
            quality: pdq.quality,
            file: CachedFile {
                info: FileInfo {
                    id: FileId(n as u64),
                    path,
                    size,
                    mtime: SystemTime::UNIX_EPOCH,
                    width: decoded.width,
                    height: decoded.height,
                    has_exif: decoded.has_exif,
                    ext: row["format"].clone(),
                },
                dhash64: dhash64(&decoded.gray256),
                dhash256: dhash256(&decoded.gray256),
                gray256: decoded.gray256,
                chroma: decoded.chroma,
                full_hash: None,
            },
        });
    }
    println!(
        "Corpus: {} images decoded+hashed in {:.1}s; {} labelled pairs",
        items.len(),
        started.elapsed().as_secs_f64(),
        pairs.len()
    );
    let low: HashSet<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.quality < PDQ_QUALITY_MIN)
        .map(|(n, _)| n)
        .collect();
    println!("Images with PDQ quality < {PDQ_QUALITY_MIN}: {}", low.len());

    // Stage 4 on every labelled pair, independent of retrieval.
    let labelled: Vec<(usize, usize, String, String)> = pairs
        .iter()
        .filter_map(|p| {
            Some((
                *index_of.get(&p["left_image_id"])?,
                *index_of.get(&p["right_image_id"])?,
                p["label"].clone(),
                p["case_family"].clone(),
            ))
        })
        .collect();
    let accepted: Vec<bool> = labelled
        .iter()
        .map(|(a, b, _, _)| verify_near(&items[*a].file, &items[*b].file, &cfg))
        .collect();

    let (mut tp, mut fnn, mut fp_hn, mut fp_en, mut unc) = (0, 0, 0, 0, 0);
    let mut by_family: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
    for ((_, _, label, family), ok) in labelled.iter().zip(&accepted) {
        let e = by_family
            .entry((label.clone(), family.clone()))
            .or_default();
        e.0 += 1;
        e.1 += usize::from(*ok);
        match (label.as_str(), ok) {
            ("positive", true) => tp += 1,
            ("positive", false) => fnn += 1,
            ("hard_negative", true) => fp_hn += 1,
            ("easy_negative", true) => fp_en += 1,
            ("uncertain", _) => unc += 1,
            _ => {}
        }
    }
    println!("\n== Stage 4 (current verify_near on labelled pairs, retrieval ignored) ==");
    println!(
        "positives accepted {tp}, rejected {fnn} | hard-negative accepted (FP) {fp_hn} | easy-negative accepted {fp_en} | uncertain {unc}"
    );
    println!(
        "{:<14} {:<40} {:>5} {:>9}",
        "label", "family", "pairs", "accepted"
    );
    for ((label, family), (n, ok)) in &by_family {
        println!("{label:<14} {family:<40} {n:>5} {ok:>9}");
    }

    // Chroma-distance range per family (worst positive / best negative).
    let mut chroma: BTreeMap<(String, String), (f64, f64)> = BTreeMap::new();
    for (a, b, label, family) in &labelled {
        if let (Some(x), Some(y)) = (&items[*a].file.chroma, &items[*b].file.chroma) {
            let d = x.distance(y);
            let e = chroma
                .entry((label.clone(), family.clone()))
                .or_insert((0.0, f64::MAX));
            e.0 = e.0.max(d);
            e.1 = e.1.min(d);
        }
    }
    println!("\nchroma distance per family (max / min):");
    for ((label, family), (hi, lo)) in &chroma {
        println!("{label:<14} {family:<40} {hi:>7.1} {lo:>7.1}");
    }

    println!(
        "\n== Stage 3 (candidate retrieval over all {} images) ==",
        items.len()
    );
    for (config, gate) in [
        (Config::Main, false),
        (Config::Pr36, false),
        (Config::V2Hash, false),
        (Config::V2Hash, true),
    ] {
        let (cand, build, query) = candidates(config, &items, cfg.max_dist, gate);
        let set: HashSet<(ImageId, ImageId)> = cand.iter().copied().collect();
        let has = |a: usize, b: usize| {
            let (a, b) = (a as ImageId, b as ImageId);
            set.contains(&if a < b { (a, b) } else { (b, a) })
        };
        let (mut pos, mut pos_hit, mut hn, mut hn_hit, mut e2e_pos, mut e2e_hn) =
            (0, 0, 0, 0, 0, 0);
        for ((a, b, label, _), ok) in labelled.iter().zip(&accepted) {
            let hit = has(*a, *b);
            match label.as_str() {
                "positive" => {
                    pos += 1;
                    pos_hit += usize::from(hit);
                    e2e_pos += usize::from(hit && *ok);
                }
                "hard_negative" => {
                    hn += 1;
                    hn_hit += usize::from(hit);
                    e2e_hn += usize::from(hit && *ok);
                }
                _ => {}
            }
        }
        let lowlow = cand
            .iter()
            .filter(|(a, b)| low.contains(&(*a as usize)) && low.contains(&(*b as usize)))
            .count();
        println!(
            "{}{}: candidates {} ({:.2}/img, {} among low-entropy pairs) | positive recall {pos_hit}/{pos} | hard-neg candidates {hn_hit}/{hn} | end-to-end accepted: pos {e2e_pos}/{pos}, hard-neg {e2e_hn}/{hn} | build {:?} query {:?}",
            config.name(),
            if gate { " +quality gate" } else { "" },
            cand.len(),
            cand.len() as f64 / items.len() as f64,
            lowlow,
            build,
            query
        );
    }
    ExitCode::SUCCESS
}

/// Synthetic 256-bit index benchmark: BK-tree vs MIH vs linear at PDQ radius.
pub fn run_index(args: &[String]) -> ExitCode {
    let sizes: Vec<usize> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let sizes = if sizes.is_empty() {
        vec![10_000, 50_000, 100_000]
    } else {
        sizes
    };
    let radius = PDQ_NEAR_DUPLICATE_MAX_DIST;
    for n in sizes {
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut hashes: Vec<[u8; 32]> = Vec::with_capacity(n);
        while hashes.len() < n {
            let mut h = [0u8; 32];
            for c in h.chunks_mut(8) {
                c.copy_from_slice(&next().to_le_bytes());
            }
            hashes.push(h);
            // Plant a near neighbour (<= 20 flipped bits) for every 10th hash.
            if hashes.len().is_multiple_of(10) && hashes.len() < n {
                let mut near = h;
                for _ in 0..(next() % 21) {
                    let bit = (next() % 256) as usize;
                    near[bit / 8] ^= 1 << (bit % 8);
                }
                hashes.push(near);
            }
        }
        println!("\nN={n}, radius {radius}, self-join over all hashes");
        let sample = n.min(5_000);
        let mut reference: Option<usize> = None;
        for name in ["linear", "bk-tree", "mih"] {
            let mut index: Box<dyn HashIndex> = match name {
                "linear" => Box::new(LinearIndex::new(HashKind::Pdq256)),
                "bk-tree" => Box::new(BkTreeIndex::new(HashKind::Pdq256)),
                _ => Box::new(MihIndex::new(
                    HashKind::Pdq256,
                    MihIndex::recommended_chunks(HashKind::Pdq256, n),
                )),
            };
            let t = Instant::now();
            for (i, h) in hashes.iter().enumerate() {
                index.insert(i as ImageId, h);
            }
            let build = t.elapsed();
            let t = Instant::now();
            let found: usize = hashes
                .iter()
                .take(sample)
                .map(|h| index.query_within(h, radius).len())
                .sum();
            let per_query = t.elapsed() / sample as u32;
            if reference.is_none() {
                reference = Some(found);
            }
            println!(
                "  {name:<8} build {build:>10.2?}  query {per_query:>10.2?}  est. full join {:>9.1?}  hits({sample} queries) {found}{}",
                per_query * n as u32,
                if Some(found) == reference {
                    ""
                } else {
                    "  MISMATCH"
                }
            );
        }
    }
    ExitCode::SUCCESS
}
