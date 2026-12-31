# DupDit — Project State

_Last verified: 2026-12-31 (UTC)_

## Sources of truth

- GitHub source, branch heads, PRs and CI are authoritative for code and completion.
- `docs/STATUS.md` is the concise product/status summary; `docs/ROADMAP.md` tracks remaining work.
- Graphify is a navigation/index layer and may lag GitHub.
- Mark work complete only after checking source, CI, or a local acceptance test.

## Current repository snapshot

- Repository: `hieu-dz-vcl/DupDit`; default branch: `main`.
- Main HEAD: `c581ebdca3aed87e8a40e9fb10eb4899254935c5` (2026-12-31).
- PR #70 (private real-image labeling workflow) and PR #71 (maintenance/docs + selected-byte totals in action confirmations) are merged.
- Commits `dc86691`, `646ef84`, and `c581ebd` delete `00_QUY_TAC.md`, `01_CONG_VIEC.md`, and `02_BAN_GIAO.md`. These files are not part of the current mainline instructions.
- Main CI run #936 was in progress at verification time. PR #71 run #910 completed successfully on Linux and Windows.
- Matching follows ADR-020: decode + normalize → pHash candidate retrieval → SSIM verification → reference-based grouping without transitive chaining. Thresholds remain provisional.
- Desktop scans use cooperative cancellation, phase progress and SQLite normalized-luma cache. The cache file is `cache.db` beside the executable and is reused when path, size and mtime match.
- Results are published after matching completes; live incremental group streaming is not implemented.
- Copy, Move and permanent Delete have confirmation and pre-action regular-file + size/mtime snapshot checks. Destination collisions use a suffix and do not overwrite.
- **Windows Trash/Recycle Bin is not implemented on main**: `WindowsPlatform::trash` returns Unsupported. It must not be described as working; it does not fall back to permanent deletion.
- CLI `scan` uses pHash + SSIM and supports optional CSV export. The `exact` command and older benchmark paths are legacy utilities, not product matching modes.
- GUI list virtualization is implemented, but 50,000-group responsiveness, Vietnamese IME/font and file actions still need manual Windows acceptance.
- Real-world matching thresholds and hard-negative false-positive rate have not been validated against a representative labelled corpus.

## Five branches awaiting PR

No open PR was returned by the repository PR search at verification time. The five active branches identified for this handoff are:

| Branch | Ahead of main | Latest observed push CI | Main changes |
|---|---:|---|---|
| `feat/matching-benchmark-harness` | 9 | run #928 success | Adds `dupdit bench-match`, labelled-pair evaluator and benchmark instructions |
| `fix/final-integration-review` | 17 | run #934 success (also #929/#930 success) | Includes benchmark harness plus file-action, worker, matching and Windows checklist fixes |
| `feat/hard-negatives-and-docs` | 20 | run #933 success | Includes benchmark/integration changes plus hard-negative fixtures/tests and docs |
| `fix/app-ui-review-2026-12-31` | 2 | run #927 failure | UI state guards, byte deduplication and per-frame clone reduction |
| `feat/m4-windows-platform` | 18 | run #935 failure | Windows Trash/Reveal/Open/long-path platform work; overlaps with integration and benchmark changes |

The three green branches are not independent: the integration branch already contains the benchmark harness, and the hard-negative branch includes the integration and benchmark work. Do not open/merge them as three separate PRs without first deciding the intended layering or removing duplicated changes. The two red branches are not merge-ready until CI is repaired and rerun.

## Active priorities

1. Select a single integration path and resolve overlap between the benchmark, final-integration and hard-negative branches.
2. Run the labelled real-image benchmark with positive variants, hard negatives and a held-out split by source image. Report candidate recall, final recall, hard-negative FPR, runtime and memory.
3. Calibrate matching thresholds only from benchmark evidence; do not add a second matching pipeline or expand scope to content edits.
4. Complete manual Windows acceptance using `docs/WINDOWS-UI-CHECKLIST.md`, including IME/font, 50,000 groups, Copy/Move/permanent Delete and explicit Trash limitation.
5. Finish decoder/RAM acceptance for the remaining documented large-image and format cases.
6. Reconcile legacy exact/dHash/GroupStore code only when the unified pipeline has regression coverage; do not expand legacy behavior.

## Working protocol

- Read `docs/STATUS.md` and the relevant section of `docs/ROADMAP.md` first.
- Verify the current branch/head and relevant PR/CI before every write.
- Work on a focused feature branch; do not push unverified changes to `main`.
- Preserve unrelated changes and never claim tests ran without observed results.
- Keep updates concise: changed files, branch/commit/PR, checks, and remaining blockers.
