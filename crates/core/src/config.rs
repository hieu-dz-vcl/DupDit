pub const HASH_VERSION: u32 = 1;

pub const DEFAULT_MIN_SHORT_SIDE: u32 = 200;
pub const DEFAULT_MIN_BYTES: u64 = 10 * 1024;
pub const DEFAULT_MAX_DIST: u32 = 10;
pub const DEFAULT_RATIO_TOL: f64 = 0.02;
pub const DEFAULT_DIST256_MULT: u32 = 4;
pub const DEFAULT_BLOCK_MAX: f64 = 8.5;

#[derive(Debug, Clone, PartialEq)]
pub struct ScanConfig {
    pub roots: Vec<std::path::PathBuf>,
    pub min_short_side: u32,
    pub min_bytes: u64,
    pub excluded_dirs: Vec<String>,
    pub max_dist: u32,
    pub ratio_tol: f64,
    pub dist256_mult: u32,
    pub block_max: f64,
    pub cache_path: std::path::PathBuf,
    pub io_threads: usize,
    pub cpu_threads: usize,
    pub mem_budget_bytes: usize,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            min_short_side: DEFAULT_MIN_SHORT_SIDE,
            min_bytes: DEFAULT_MIN_BYTES,
            excluded_dirs: vec![
                "$recycle.bin".to_string(),
                "system volume information".to_string(),
                "node_modules".to_string(),
                ".git".to_string(),
                "cache".to_string(),
                "caches".to_string(),
                "gpucache".to_string(),
                "shadercache".to_string(),
                "thumbnails".to_string(),
                "temp".to_string(),
                "tmp".to_string(),
            ],
            max_dist: DEFAULT_MAX_DIST,
            ratio_tol: DEFAULT_RATIO_TOL,
            dist256_mult: DEFAULT_DIST256_MULT,
            block_max: DEFAULT_BLOCK_MAX,
            cache_path: std::path::PathBuf::from("dupdit-cache.db"),
            io_threads: 1,
            cpu_threads: 1,
            mem_budget_bytes: 512 * 1024 * 1024,
        }
    }
}
