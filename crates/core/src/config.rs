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
/// Side (in pixels of the 256x256 gray image) of the cells compared by the block gate.
pub const BLOCK_CELL: usize = 16;
/// Largest allowed per-cell mean difference after fitting a global gain/offset
/// (tolerates brightness/contrast edits and compression; rejects local edits).
pub const DEFAULT_BLOCK_MEAN_MAX: f64 = 16.0;
/// Images whose PDQ gradient quality is below this have too little structure for
/// perceptual hashing to tell them apart; they only match near pixel-for-pixel.
pub const LOW_ENTROPY_QUALITY_MAX: u8 = crate::pdq::PDQ_QUALITY_MIN;
/// Largest per-pixel gray difference allowed when a low-entropy image is involved.
pub const LOW_ENTROPY_MAX_ABS_DIFF: u8 = 2;
/// Largest mean `|Δu|+|Δv|` between color signatures for two files to auto-match.
pub const DEFAULT_CHROMA_MAX: f64 = 12.0;
/// Gain used by the lighting fit is clamped to this range.
pub const FIT_GAIN_RANGE: (f64, f64) = (0.3, 3.0);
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
    pub block_mean_max: f64,
    pub chroma_max: f64,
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
            block_mean_max: DEFAULT_BLOCK_MEAN_MAX,
            chroma_max: DEFAULT_CHROMA_MAX,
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
        assert!((cfg.block_mean_max - 16.0).abs() < f64::EPSILON);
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
