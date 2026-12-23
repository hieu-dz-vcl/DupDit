use dupdit_core::config::{ScanConfig, HASH_VERSION};
use dupdit_core::platform::StubPlatform;

#[test]
fn scaffold_config_has_safe_defaults() {
    let config = ScanConfig::default();
    assert_eq!(config.min_bytes, 10 * 1024);
    assert_eq!(config.max_dist, 10);
    assert_eq!(HASH_VERSION, 1);
    assert!(!config.excluded_dirs.is_empty());
}

#[test]
fn non_windows_stub_exists() {
    let _platform = StubPlatform;
}
