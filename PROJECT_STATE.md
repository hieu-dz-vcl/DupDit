# DupDit — Project State

_Last verified: 2026-12-24 (UTC)_

## Sources of truth
- GitHub source, branch heads, PRs and CI are authoritative for code and completion.
- Graphify is a navigation/index layer, not a substitute for checking current GitHub source.
- This file tracks status and hand-off context only; never copy full chat history here.
- Mark work complete only after checking relevant code/PR/CI or local acceptance test.

## Current repository snapshot

- Matching specification updated on 2026-12-27: see `docs/DECISIONS.md` ADR-020, `docs/SPEC.md`, `docs/ARCHITECTURE.md` and `docs/benchmark/near_duplicate_search.md`. This is a docs-only direction update; implementation still uses legacy exact/dHash code until a separate implementation task.
- Repository: `hieu-dz-vcl/DupDit`; default branch: `main`.
- Branch inventory: 50 branches observed on 2026-12-24. Do not bulk-delete; classify by open PR, ancestry and unique commits first.
- Graphify is connected; its index can lag GitHub and must be treated as navigation only.

## Open PRs — live snapshot 2026-12-24
- #40 `test: cover batched GroupStore event updates`: stacked on #38. Fixed a rustfmt-only failure in `crates/core/src/scan.rs` on branch `test/groupstore-batch-event-diff`, commit `a6003e49f6de1beebd64dde6ffc8f6b7a0f983e0`. New CI result not yet observed; do not mark green.
- #39 draft: labelled near-duplicate benchmark protocol and empty templates. No corpus scores or real evaluation yet.
- #38 draft: batched GroupStore ingestion. Await CI and performance measurement.
- #37 draft: Windows preview candidate; requires Windows smoke test.
- #36 draft: dHash64 + pHash64 candidate retrieval. Requires CI, Windows build, and labelled 40k/200k corpus evaluation; keep final verifier gates unchanged.
- #35 draft: beige theme/readability changes. Visually overlaps #37; compare diffs before deciding whether one supersedes the other.
- #32: GroupStore member lookup index. Check ancestry/overlap with #30 before merging.
- #30: M1e GroupStore invariant/property tests.
- #22: 200 MiB image file limit.

## Active priorities
1. Matching direction is now ADR-020: one pipeline, pHash candidate retrieval + SSIM verification, focused on versions of the same source image after recompression, resize/downsampling and format conversion.
2. PR #36's dHash64 + pHash64 multi-hash experiment is superseded as a product direction; do not merge it as the final matching solution without re-scoping and benchmark evidence.
3. Build a private labelled corpus with positive variants and hard negatives across varied image content. Measure candidate recall, final recall and hard-negative false-positive rate before selecting thresholds.
4. Treat current exact/dHash/SamePixels implementation as legacy code. Do not expand it; replace/remove only after the pHash + SSIM path is tested and safe.
5. Continue branch/PR cleanup by ancestry and unique commits; do not bulk-delete branches.
6. Require each agent task to state one objective, scope, dependencies, acceptance criteria, tests, and evidence. No parallel tasks that edit the same subsystem without an explicit dependency plan.

## Low-context handoff protocol
- At task start, read this file first; then check only live branch/PR/CI data relevant to the task.
- Use Graphify skeleton/ranked-file queries to locate code; request full bodies only for the few symbols being changed.
- Recall Graphify Memory only for the current task's files/symbols, using compact output and a small budget. Do not dump general memories.
- Do not reread unrelated chat history, the whole repository, or unchanged files.
- Keep progress reports to: result, changed files, branch/commit/PR, tests actually run, next blocker.
- Update this file only when durable project state changes; keep it concise.
- GitHub is code state; this file is handoff state; Graphify is code navigation. None is a substitute for the others.

## Working protocol
- Start by checking current branch/commit and relevant PR status.
- Before editing, inspect current GitHub source and recall relevant Graphify notes.
- Work on a focused branch; do not push unverified changes to main.
- Never claim tests/builds ran unless tool output proves they ran.
- State unknowns rather than infer completion.
