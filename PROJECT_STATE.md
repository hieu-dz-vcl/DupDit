# DupDit — Project State

_Last verified: 2026-12-30 (UTC)_

## Sources of truth

- GitHub source, branch heads, PRs and CI are authoritative for code and completion.
- `docs/STATUS.md` is the concise product/status summary; `docs/ROADMAP.md` tracks remaining work.
- Graphify is a navigation/index layer and may lag GitHub.
- Mark work complete only after checking source, CI, or a local acceptance test.

## Current repository snapshot

- Repository: `hieu-dz-vcl/DupDit`; default branch: `main`.
- Main head at verification: `816981eb778379627c43e9e3cd9449af320cc4e9` (PR #69).
- Latest observed main CI: run #902, Linux and Windows workflow completed successfully.
- Matching follows ADR-020: pHash candidate retrieval → SSIM verification → reference-based grouping without transitive chaining. Thresholds remain provisional pending labelled real-image evaluation.
- Desktop scans now use the matching pipeline, cooperative cancellation, progress reporting, and SQLite caching of normalized luma.
- Desktop Copy/Move/Trash/permanent Delete actions are wired with confirmation and size/mtime snapshot checks. Windows manual testing is still required.
- CLI `scan` uses the pHash + SSIM pipeline and supports optional CSV export. The `exact` command and older benchmark paths are legacy utilities, not product matching modes.
- Results are published after matching completes; live incremental group streaming is not implemented.
- Windows IME/font behavior, 50,000-row responsiveness, and file actions still need manual acceptance using disposable test data.
- Matching thresholds and hard-negative false-positive rate have not been validated against a representative real-world labelled corpus.

## Active priorities

1. Complete the private labelled-image benchmark: positive variants, hard negatives, held-out split by source image, candidate recall, final recall, hard-negative FPR, runtime and memory.
2. Calibrate matching thresholds only from benchmark evidence; do not add a second matching pipeline or expand scope to content edits.
3. Complete Windows manual acceptance using `docs/WINDOWS-UI-CHECKLIST.md`.
4. Finish decoder/RAM acceptance for the remaining documented large-image and format cases.
5. Reconcile legacy exact/dHash/GroupStore code only when the unified pipeline has regression coverage; do not expand legacy behavior.
6. Continue branch cleanup by checking PR state, ancestry and unique commits. Do not bulk-delete branches.

## Working protocol

- Read `docs/STATUS.md` and the relevant section of `docs/ROADMAP.md` first.
- Verify the current branch/head and relevant PR/CI before every write.
- Work on a focused feature branch; do not push unverified changes to `main`.
- Preserve unrelated changes and never claim tests ran without observed results.
- Keep updates concise: changed files, branch/commit/PR, checks, and remaining blockers.
