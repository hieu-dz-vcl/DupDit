# DupDit — Project State

_Verified: 2026-12-31 (UTC)_

## Sources of truth

- GitHub source, branch heads, PRs and CI are authoritative for code and completion.
- `docs/STATUS.md` is the concise product/status summary; `docs/ROADMAP.md` tracks remaining work.
- Graphify is a navigation/index layer and may lag GitHub.
- Mark work complete only after checking source, CI, or a local acceptance test.

## Current repository snapshot (baseline and active work)

- Repository: `hieu-dz-vcl/DupDit`; default branch: `main`.
- Current `main` head: `c581ebdca3aed87e8a40e9fb10eb4899254935c5` (three task handoff files removed).
- `fix/daily-review-2026-12-31` head: `13e2080c068ed2d9fc89058bdf83fc3b957aec30`; this feature branch is based on that head and has not been merged into `main`.
- Matching follows ADR-020: pHash candidate retrieval → SSIM verification → reference-based grouping without transitive chaining. Thresholds remain provisional pending labelled real-image evaluation.
- Desktop scans now use the matching pipeline, cooperative cancellation, progress reporting, and SQLite caching of normalized luma.
- Desktop Copy/Move/Trash/permanent Delete actions are wired with confirmation and size/mtime snapshot checks. Windows manual testing is still required.
- CLI `scan` uses the pHash + SSIM pipeline and supports optional CSV export. The `exact` command and older benchmark paths are legacy utilities, not product matching modes.
- Results are published after matching completes; live incremental group streaming is not implemented.
- Windows IME/font behavior, 50,000-row responsiveness, and file actions still need manual acceptance using disposable test data.
- Matching thresholds and hard-negative false-positive rate have not been validated against a representative real-world labelled corpus.

## Active priorities

- Active implementation branch: `feat/m1ef-bench-tests-docs`. Do not treat its changes as present on `main` until the PR is merged.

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

## M1e/M1f review note (2026-12-31)

- Synthetic matching fixtures now include JPEG recompression and resize-positive pairs, plus six deterministic shared-layout/palette hard-negative pairs. These fixtures are not real-world benchmark evidence.
- The Windows manual checklist is reduced to the required user-facing acceptance cases.
- The labelled benchmark protocol now specifies a held-out report table and explicitly marks unmeasured per-stage timings as `NOT MEASURED`.
- `dupdit bench` still uses legacy exact/dHash work; per-stage timing for the ADR-020 pHash → SSIM path remains unresolved. Do not mark M1f complete until corrected and verified.
- The required Cargo commands were not run in the cloud environment for this change; CI is the next verification gate.
