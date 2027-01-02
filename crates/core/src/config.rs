use std::path::PathBuf;

/// Bump whenever perceptual hash computation or gray256 normalization changes.
/// Any SQLite cache whose stored `hash_version` differs is invalidated and rescanned.
pub const HASH_VERSION: u32 = 2;

pub const DEFAULT_MIN_SHORT_SIDE: u32 = 200;
pub const DEFAULT_MIN_BYTES: u64 = 10 * 1024;
/// Hard input-file safety limit required by ADR-018 (200 MiB).
/// The boundary is inclusive: exactly 200 MiB is accepted.
pub const MAX_IMAGE_FILE_BYTES: u64 = 200 * 1024 * 1024;
pub const DEFAULT_MAX_DIST: u32 = 10;
pub const DEFAULT_RATIO_TOL: f64 = 0.02;
pub const DEFAULT_DIST256_MULT: u32 = 4;
pub const DEFAULT_BLOCK_MAX: f64 = 8.5;
pub const DEFAULT_MEM_BUDGET_BYTES: u64 = 512 * 1024 * 1024;

pub const DEFAULT_EXTENSIONS: &[&str] =
    &["jpg", "jpeg", "png", "webp", "avif", "bmp", "tif", "tiff"];

pub const DEFAULT_EXCLUDED_DIRS: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "node_modules",
    ".git",
    "cache",
    "caches",
    "gpucache",
    "shadercache",
    "thumbnails",
    "temp",
    "tmp",
];

/// Provisional matching defaults. They only make the pipeline runnable; none of
/// them is a validated product threshold. Final values are chosen from benchmark
/// data (positive pairs + hard negatives) in the benchmark PR, per ADR-020.
pub const PROVISIONAL_PHASH_MAX_DISTANCE: u32 = 10;
pub const PROVISIONAL_SSIM_MIN_SCORE: f64 = 0.90;
pub const PROVISIONAL_MAX_ASPECT_RATIO_DIFF: f64 = 0.02;
pub const PROVISIONAL_SSIM_MAX_DIM: u32 = 256;
pub const PROVISIONAL_SSIM_MIN_DIM: u32 = 64;

/// Thresholds of the pHash candidate retrieval + SSIM verification pipeline.
///
/// **Every value is provisional.** The defaults are not benchmarked and must not
/// be treated as product thresholds; they will be fixed from measured candidate
/// recall, final recall and hard-negative false-positive rate (ADR-020).
///
/// The background that transparent pixels are composited over is deliberately
/// not a field: it is the constant [`crate::decode::gray::ALPHA_BACKGROUND_LUMA`]
/// because it is baked into the decoded and cached grayscale data.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchingThresholds {
    /// Largest Hamming distance (0..=64) between two 64-bit pHashes for a pair
    /// to become an SSIM candidate.
    pub phash_max_distance: u32,
    /// Minimum mean SSIM (luma) for a candidate to be accepted.
    pub ssim_min_score: f64,
    /// Largest relative aspect-ratio difference (0..=1) allowed before SSIM.
    pub max_aspect_ratio_diff: f64,
    /// Longest side, in pixels, of the luma image SSIM runs on. The decoders
    /// provide a 256-pixel normalized matrix, so values above
    /// [`crate::normalize::NORMALIZED_SOURCE_SIDE`] are rejected.
    pub ssim_max_dim: u32,
    /// Smallest longest side SSIM runs on. Smaller images are enlarged to it.
    pub ssim_min_dim: u32,
}

impl Default for MatchingThresholds {
    fn default() -> Self {
        Self {
            phash_max_distance: PROVISIONAL_PHASH_MAX_DISTANCE,
            ssim_min_score: PROVISIONAL_SSIM_MIN_SCORE,
            max_aspect_ratio_diff: PROVISIONAL_MAX_ASPECT_RATIO_DIFF,
            ssim_max_dim: PROVISIONAL_SSIM_MAX_DIM,
            ssim_min_dim: PROVISIONAL_SSIM_MIN_DIM,
        }
    }
}

/// Determines which modification timestamp wins when resolution, size, and EXIF tie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MtimeTieBreak {
    #[default]
    OlderFirst,
    NewerFirst,
}

/// Configuration for a duplicate scan.
///
/// All matching thresholds and filtering defaults live here so magic numbers
/// are never scattered across the codebase.
#[derive(Debug, Clone)]
pub struct ScanConfig {
    pub roots: Vec<PathBuf>,
    pub min_short_side: u32,
    pub min_bytes: u64,
    pub excluded_dirs: Vec<String>,
    pub extensions: Vec<String>,
    pub max_dist: u32,
    pub ratio_tol: f64,
    pub dist256_mult: u32,
    pub block_max: f64,
    /// Thresholds of the pHash + SSIM pipeline (ADR-020); all provisional.
    pub matching: MatchingThresholds,
    pub cache_path: Option<PathBuf>,
    pub io_threads: Option<usize>,
    pub cpu_threads: Option<usize>,
    pub mem_budget_bytes: u64,
    pub mtime_tie_break: MtimeTieBreak,
}

impl ScanConfig {
    /// Creates a `ScanConfig` with default thresholds and filter lists.
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            min_short_side: DEFAULT_MIN_SHORT_SIDE,
            min_bytes: DEFAULT_MIN_BYTES,
            excluded_dirs: DEFAULT_EXCLUDED_DIRS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            extensions: DEFAULT_EXTENSIONS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            max_dist: DEFAULT_MAX_DIST,
            ratio_tol: DEFAULT_RATIO_TOL,
            dist256_mult: DEFAULT_DIST256_MULT,
            block_max: DEFAULT_BLOCK_MAX,
            matching: MatchingThresholds::default(),
            cache_path: None,
            io_threads: None,
            cpu_threads: None,
            mem_budget_bytes: DEFAULT_MEM_BUDGET_BYTES,
            mtime_tie_break: MtimeTieBreak::default(),
        }
    }

    /// Maximum allowed Hamming distance on 256-bit dHash.
    pub fn max_dist256(&self) -> u32 {
        self.dist256_mult.saturating_mul(self.max_dist)
    }

    /// Returns true if the given extension (with or without leading dot) is scanned.
    ///
    /// Whitespace and a leading dot are ignored for both configured and queried
    /// extensions, so values entered through a settings UI behave consistently.
    pub fn allows_extension(&self, ext: &str) -> bool {
        let normalized = normalize_extension(ext);
        !normalized.is_empty()
            && self
                .extensions
                .iter()
                .any(|allowed| normalize_extension(allowed) == normalized)
    }

    /// Returns true if the given directory name should be skipped (case-insensitive).
    ///
    /// Surrounding whitespace is ignored, but path components are not: entries
    /// represent directory names rather than paths.
    pub fn is_excluded_dir(&self, dir_name: &str) -> bool {
        let normalized = dir_name.trim();
        !normalized.is_empty()
            && self
                .excluded_dirs
                .iter()
                .any(|excluded| excluded.trim().eq_ignore_ascii_case(normalized))
    }
}

fn normalize_extension(extension: &str) -> String {
    extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_spec_thresholds() {
        let cfg = ScanConfig::new(vec![]);
        assert_eq!(cfg.min_short_side, 200);
        assert_eq!(cfg.min_bytes, 10 * 1024);
        assert_eq!(MAX_IMAGE_FILE_BYTES, 209_715_200);
        assert_eq!(cfg.max_dist, 10);
        assert_eq!(cfg.max_dist256(), 40);
        assert!((cfg.ratio_tol - 0.02).abs() < f64::EPSILON);
        assert!((cfg.block_max - 8.5).abs() < f64::EPSILON);
        assert!(cfg.allows_extension("JPG"));
        assert!(cfg.allows_extension(".tiff"));
        assert!(!cfg.allows_extension("gif"));
        assert!(cfg.is_excluded_dir("$Recycle.Bin"));
        assert!(cfg.is_excluded_dir("NODE_MODULES"));
        assert!(!cfg.is_excluded_dir("Photos"));
    }

    #[test]
    fn extension_matching_normalizes_user_input_and_configuration() {
        let mut cfg = ScanConfig::new(vec![]);
        cfg.extensions = vec![" .JpG ".into(), " png ".into()];

        assert!(cfg.allows_extension("jpg"));
        assert!(cfg.allows_extension(" .PNG "));
        assert!(!cfg.allows_extension(" .gif "));
        assert!(!cfg.allows_extension(" . "));
    }

    #[test]
    fn excluded_directory_matching_ignores_surrounding_whitespace() {
        let mut cfg = ScanConfig::new(vec![]);
        cfg.excluded_dirs = vec![" node_modules ".into(), ".GIT".into()];

        assert!(cfg.is_excluded_dir("NODE_MODULES"));
        assert!(cfg.is_excluded_dir(" .git "));
        assert!(!cfg.is_excluded_dir("node_modules_backup"));
        assert!(!cfg.is_excluded_dir("   "));
    }
}
