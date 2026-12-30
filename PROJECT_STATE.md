# DupDit — Project State

_Last verified: 2026-12-30 (main, after PR #68)_

## Sources of truth

- GitHub `main`, merged PRs and CI are authoritative for implementation state.
- ADR-020 in `docs/DECISIONS.md` is authoritative for product matching direction.
- This file is a concise hand-off snapshot, not a second specification.
- Graphify is navigation/index only; verify current GitHub source before relying on it.

## Product and matching invariants

- Product goal: find versions of the same source image after recompression, resize/downsampling and format conversion.
- One matching pipeline only: decode + normalize → pHash candidate retrieval → SSIM verification → reference-based grouping.
- pHash retrieves candidates; SSIM verifies. No transitive grouping: each member must match the group's reference directly.
- No separate byte-exact mode or parallel exact/dHash/SamePixels matching pipeline. Do not expand legacy exact, dHash, BK-tree or SamePixels code as product functionality.
- Do not target crop, watermark, added text, intentional content edits, or images that merely share subject/layout.
- Thresholds and normalization parameters require labelled positive pairs and hard negatives. Report candidate recall, final recall, hard-negative false-positive rate, runtime and memory before selecting production values.

## Main state after PR #68

Merged PRs #61–#68:

- **#61 — Windows portable release:** adds tag-triggered Windows x64 packaging and checksums. A release still requires a version tag; merging the workflow alone does not mean a release asset has been published.
- **#62 — SSIM/aspect-ratio/scan-worker fixes:** hardens matching gates and worker behavior.
- **#63 — README:** rewrites project overview, usage, limitations and development status.
- **#64 — CLI migration:** `dupdit scan` uses the unified pHash + SSIM matcher instead of the legacy dHash path.
- **#65 — M1C_BENCH:** records the verified CI benchmark result for the 139 MP PNG case.
- **#66 — scan cancellation/progress:** adds cooperative cancellation and progress status reporting/streaming.
- **#67 — safe file operations:** adds verified Copy, Move, Trash and Delete operations in core.
- **#68 — GUI file operations:** wires the verified operations into the app with a confirmation dialog.

Therefore, previous STATUS statements that CLI still uses dHash, that file operations are not implemented, or that #60 is still the latest validation step are stale.

## Current implementation notes / boundaries

- GUI worker and CLI scan now use pHash + SSIM.
- Core has cancellation/progress support; GUI surfaces scan progress and cancellation.
- Copy/Move/Delete/Trash are implemented in core and wired into the GUI with confirmation. Continue to verify no-overwrite behavior and stale-file checks through tests/CI; do not infer broader Windows manual validation from a merged PR alone.
- The #65 benchmark is a recorded 139 MP synthetic PNG result. It does not establish matching quality on a representative labelled corpus or complete the matching-threshold benchmark.
- Legacy exact/dHash/BK-tree/SamePixels code may remain in the repository during migration/cleanup. Its presence is not product scope and must not be extended. Keep documentation clear that the product pipeline is pHash + SSIM only.
- The 200 MiB input-file limit remains in force.
- Windows-specific runtime behavior and GUI/IME usability require Windows CI and, where applicable, manual smoke testing.

## Open work

- **PR #69 is open and not part of main:** adds further pHash + SSIM cancellation/progress integration and SQLite cache work. Review its implementation and CI before treating it as complete. Its notes mention a byte-identical clustering step in `exact.rs`; check that against ADR-020's single-pipeline invariant and do not turn it into a separate exact matching mode.
- Build a labelled, diverse corpus of positive variants and hard negatives; add the benchmark harness and determine thresholds from measured recall/FPR.
- Verify remaining cache integration and avoid retaining redundant legacy matching paths after the unified pipeline is fully established.
- Complete remaining decoder/platform acceptance work tracked in `docs/STATUS.md` and `docs/ROADMAP.md`; do not copy stale PR numbers or old milestone status from this file.
- Perform Windows manual smoke tests for UI, file actions, paths and IME where CI cannot establish behavior.

## Handoff protocol

- Check current `main`, open PRs and CI before each new task.
- Read `docs/STATUS.md`, `docs/ROADMAP.md`, `docs/ARCHITECTURE.md` and relevant ADRs only as needed.
- Work on a focused feature branch; do not push unverified changes to `main`.
- Run focused tests first, then relevant workspace checks. Report only commands actually run and results observed.
- Keep changes scoped; update this file only when durable project state changes.
