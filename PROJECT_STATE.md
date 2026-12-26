# DupDit — Project State

_Last verified: 2026-12-24 (UTC)_

## Sources of truth
- GitHub source, branch heads, PRs and CI are authoritative for code and completion.
- Graphify is a navigation/index layer, not a substitute for checking current GitHub source.
- This file tracks status and hand-off context only; never copy full chat history here.
- Mark work complete only after checking relevant code/PR/CI or local acceptance test.

## Current repository snapshot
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
1. Stabilize open PR chains: #38 is the base for #40; verify CI bottom-up and do not merge dependent work before its base is validated.
2. Verify #32/#30 and #35/#37 overlap/ancestry; choose one canonical implementation per concern.
3. Keep #36 draft until labelled search-quality evaluation exists. Candidate recall, final verifier recall, and hard-negative false-positive rate must be reported separately.
4. Build a private, project-separated labelled corpus with positive and hard-negative pairs across varied image content and visual styles, including visually similar layouts with different underlying content. No benchmark score is currently established.
5. Classify all 50 branches against open PRs and unique commits before deleting anything.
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
