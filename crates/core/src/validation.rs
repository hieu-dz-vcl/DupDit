//! Validation for scan configuration before starting expensive work.

use crate::config::{MatchingThresholds, ScanConfig};
use crate::normalize::NORMALIZED_SOURCE_SIDE;
use crate::ssim::SSIM_WINDOW;

/// A configuration field that prevents a scan from starting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigIssue {
    pub field: &'static str,
    pub message: &'static str,
}

/// Validates values that would otherwise cause invalid matching or unusable worker pools.
///
/// This function is deliberately side-effect free. It does not inspect or modify
/// any path on disk.
pub fn validate_config(config: &ScanConfig) -> Result<(), Vec<ConfigIssue>> {
    let mut issues = Vec::new();

    if config.roots.is_empty() {
        issues.push(ConfigIssue {
            field: "roots",
            message: "at least one scan root is required",
        });
    }
    if config.min_short_side == 0 {
        issues.push(ConfigIssue {
            field: "min_short_side",
            message: "must be greater than zero",
        });
    }
    if config.max_dist > 64 {
        issues.push(ConfigIssue {
            field: "max_dist",
            message: "must not exceed the 64-bit dHash width",
        });
    }
    if !config.ratio_tol.is_finite() || !(0.0..=1.0).contains(&config.ratio_tol) {
        issues.push(ConfigIssue {
            field: "ratio_tol",
            message: "must be finite and between 0 and 1",
        });
    }
    if !config.block_max.is_finite() || config.block_max < 0.0 {
        issues.push(ConfigIssue {
            field: "block_max",
            message: "must be finite and non-negative",
        });
    }
    collect_matching_issues(&config.matching, &mut issues);
    if config.mem_budget_bytes == 0 {
        issues.push(ConfigIssue {
            field: "mem_budget_bytes",
            message: "must be greater than zero",
        });
    }
    if config.io_threads == Some(0) {
        issues.push(ConfigIssue {
            field: "io_threads",
            message: "must be greater than zero when specified",
        });
    }
    if config.cpu_threads == Some(0) {
        issues.push(ConfigIssue {
            field: "cpu_threads",
            message: "must be greater than zero when specified",
        });
    }
    if config
        .extensions
        .iter()
        .any(|ext| ext.trim().trim_start_matches('.').is_empty())
    {
        issues.push(ConfigIssue {
            field: "extensions",
            message: "must contain a non-empty extension after trimming whitespace and leading dots",
        });
    }
    if config
        .excluded_dirs
        .iter()
        .any(|name| name.trim().is_empty())
    {
        issues.push(ConfigIssue {
            field: "excluded_dirs",
            message: "must not contain empty directory names",
        });
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// Validates only the pHash + SSIM thresholds, for callers that already hold a file list.
pub fn validate_matching(matching: &MatchingThresholds) -> Result<(), Vec<ConfigIssue>> {
    let mut issues = Vec::new();
    collect_matching_issues(matching, &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

fn collect_matching_issues(matching: &MatchingThresholds, issues: &mut Vec<ConfigIssue>) {
    if matching.phash_max_distance > 64 {
        issues.push(ConfigIssue {
            field: "matching.phash_max_distance",
            message: "must not exceed the 64-bit pHash width",
        });
    }
    if !matching.ssim_min_score.is_finite() || !(0.0..=1.0).contains(&matching.ssim_min_score) {
        issues.push(ConfigIssue {
            field: "matching.ssim_min_score",
            message: "must be finite and between 0 and 1",
        });
    }
    if !matching.max_aspect_ratio_diff.is_finite()
        || !(0.0..=1.0).contains(&matching.max_aspect_ratio_diff)
    {
        issues.push(ConfigIssue {
            field: "matching.max_aspect_ratio_diff",
            message: "must be finite and between 0 and 1",
        });
    }
    if matching.ssim_min_dim < SSIM_WINDOW as u32 {
        issues.push(ConfigIssue {
            field: "matching.ssim_min_dim",
            message: "must be at least the SSIM window size (11)",
        });
    }
    if matching.ssim_max_dim < matching.ssim_min_dim
        || matching.ssim_max_dim > NORMALIZED_SOURCE_SIDE
    {
        issues.push(ConfigIssue {
            field: "matching.ssim_max_dim",
            message: "must be between ssim_min_dim and the 256-pixel normalized source",
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_thresholds_are_validated() {
        let mut config = ScanConfig::new(vec!["photos".into()]);
        config.matching.phash_max_distance = 65;
        config.matching.ssim_min_score = f64::NAN;
        config.matching.max_aspect_ratio_diff = 1.5;
        config.matching.ssim_min_dim = 5;
        config.matching.ssim_max_dim = 300;

        let issues = validate_config(&config).unwrap_err();
        let fields: Vec<_> = issues.iter().map(|issue| issue.field).collect();
        assert_eq!(
            fields,
            [
                "matching.phash_max_distance",
                "matching.ssim_min_score",
                "matching.max_aspect_ratio_diff",
                "matching.ssim_min_dim",
                "matching.ssim_max_dim",
            ]
        );

        let mut inverted = ScanConfig::new(vec!["photos".into()]);
        inverted.matching.ssim_min_dim = 128;
        inverted.matching.ssim_max_dim = 64;
        let issues = validate_config(&inverted).unwrap_err();
        assert_eq!(issues[0].field, "matching.ssim_max_dim");
    }

    #[test]
    fn accepts_matching_threshold_boundaries() {
        let mut config = ScanConfig::new(vec!["photos".into()]);
        config.matching.phash_max_distance = 64;
        config.matching.ssim_min_score = 1.0;
        config.matching.max_aspect_ratio_diff = 0.0;
        config.matching.ssim_min_dim = 11;
        config.matching.ssim_max_dim = 256;
        assert_eq!(validate_config(&config), Ok(()));
    }

    #[test]
    fn accepts_default_scan_configuration() {
        let config = ScanConfig::new(vec!["photos".into()]);
        assert_eq!(validate_config(&config), Ok(()));
    }

    #[test]
    fn reports_all_invalid_fields_in_one_pass() {
        let mut config = ScanConfig::new(Vec::new());
        config.min_short_side = 0;
        config.max_dist = 65;
        config.ratio_tol = f64::NAN;
        config.block_max = f64::INFINITY;
        config.mem_budget_bytes = 0;
        config.io_threads = Some(0);
        config.cpu_threads = Some(0);
        config.extensions.push("  ".to_owned());
        config.excluded_dirs.push(String::new());

        let issues = validate_config(&config).unwrap_err();
        let fields: Vec<_> = issues.iter().map(|issue| issue.field).collect();

        assert_eq!(
            fields,
            [
                "roots",
                "min_short_side",
                "max_dist",
                "ratio_tol",
                "block_max",
                "mem_budget_bytes",
                "io_threads",
                "cpu_threads",
                "extensions",
                "excluded_dirs",
            ]
        );
    }

    #[test]
    fn rejects_extensions_that_normalize_to_empty() {
        let mut config = ScanConfig::new(vec!["photos".into()]);
        config.extensions = vec![" . ".into(), "...".into()];

        let issues = validate_config(&config).unwrap_err();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].field, "extensions");
    }

    #[test]
    fn accepts_inclusive_validation_boundaries() {
        let mut config = ScanConfig::new(vec!["photos".into()]);
        config.min_short_side = 1;
        config.max_dist = 64;
        config.ratio_tol = 0.0;
        config.block_max = 0.0;
        config.mem_budget_bytes = 1;
        config.io_threads = Some(1);
        config.cpu_threads = Some(1);

        assert_eq!(validate_config(&config), Ok(()));

        config.ratio_tol = 1.0;
        assert_eq!(validate_config(&config), Ok(()));
    }

    #[test]
    fn rejects_thresholds_outside_their_documented_ranges() {
        for ratio_tol in [-0.001, 1.001] {
            let mut config = ScanConfig::new(vec!["photos".into()]);
            config.ratio_tol = ratio_tol;

            let issues = validate_config(&config).unwrap_err();
            assert_eq!(
                issues.iter().map(|issue| issue.field).collect::<Vec<_>>(),
                ["ratio_tol"]
            );
        }

        for block_max in [-0.001, f64::NEG_INFINITY] {
            let mut config = ScanConfig::new(vec!["photos".into()]);
            config.block_max = block_max;

            let issues = validate_config(&config).unwrap_err();
            assert_eq!(
                issues.iter().map(|issue| issue.field).collect::<Vec<_>>(),
                ["block_max"]
            );
        }
    }

    #[test]
    fn accepts_zero_minimum_file_size_and_unbounded_hash256_multiplier() {
        let mut config = ScanConfig::new(vec!["photos".into()]);
        config.min_bytes = 0;
        config.dist256_mult = u32::MAX;

        assert_eq!(validate_config(&config), Ok(()));
    }
}
