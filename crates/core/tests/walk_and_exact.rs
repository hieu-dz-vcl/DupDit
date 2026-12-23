use dupdit_core::config::ScanConfig;
use dupdit_core::exact::find_exact_groups;
use dupdit_core::platform::default_platform;
use dupdit_core::walk::walk_roots;
use dupdit_testkit::{FolderFingerprint, SuiteMatchKind, build_acceptance_suite};

#[test]
fn acceptance_suite_exact_group_and_read_only_invariant() {
    let suite = build_acceptance_suite();
    let root = suite.dir.path().to_path_buf();

    let before = FolderFingerprint::capture(&root).unwrap();

    let cfg = ScanConfig::new(vec![root.clone()]);
    let platform = default_platform();
    let walked = walk_roots(&cfg, platform.as_ref());
    let exact = find_exact_groups(&walked.files);

    let after = FolderFingerprint::capture(&root).unwrap();
    before.assert_unchanged(&after);

    // Every file in the exact expected group must be grouped together.
    let expected_exact = suite
        .expected_groups
        .iter()
        .find(|g| g.kind == SuiteMatchKind::Exact)
        .expect("acceptance suite must include an exact group");

    // Match the canonical long-path form returned by walk_roots on Windows.
    // canonicalize also resolves the runner's 8.3 short-name aliases.
    let mut expected_paths: Vec<_> = expected_exact
        .members
        .iter()
        .map(|path| std::fs::canonicalize(path).unwrap())
        .collect();
    expected_paths.sort();

    assert_eq!(
        exact.groups.len(),
        1,
        "expected exactly 1 byte-identical group, got {:?}",
        exact.groups
    );

    let mut actual_paths: Vec<_> = exact.groups[0]
        .members
        .iter()
        .map(|m| m.path.clone())
        .collect();
    actual_paths.sort();
    assert_eq!(actual_paths, expected_paths);
}
