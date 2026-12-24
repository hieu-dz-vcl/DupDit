# DupDit — Project State

_Last verified: 2026-12-24 (UTC)_

## Sources of truth
- GitHub source, branch heads and CI are authoritative for code and completion.
- Graphify is a navigation/index layer, not a substitute for checking current GitHub source.
- This file tracks status and hand-off context only; never copy full chat history here.
- Mark work complete only after checking relevant code/PR/CI or local acceptance test.

## Current repository snapshot
- Repository: `hieu-dz-vcl/DupDit`; default branch: `main`.
- Graphify: connected and queryable; last observed index had 725 nodes.
- Graphify Free indexes README.md only from repository documents; code graph remains available.

## Recent verified development
- GroupStore: mutable hash index, skip-unaffected-rebuild fast path, randomized batch-mutation tests.
- Scanner: directory traversal and exact duplicate hashing made cancellable; cancellation tests added.
- Scan progress: reclaimable bytes calculated/reported during scan and final summary.
- UI: bounded duplicate-image thumbnail previews.
- These are recent commit-history observations, not proof that every release acceptance check passed.

## Open PR snapshot — recheck before acting
- #36 draft: multi-hash near-duplicate candidate retrieval (dHash + DCT pHash). Needs CI, Windows build, labelled 40k/200k corpus benchmark, and architectural-drawing positive/negative evaluation.
- #35 draft: beige theme, 1.5x text, aligned result dividers.
- #32 GroupStore member lookup index; #30 M1e GroupStore invariants; #22 200 MiB image file limit.

## Active priorities
1. Improve search quality. Inspect #36 and preserve SPEC verifier gates: broader candidate retrieval must not bypass final duplicate verification.
2. Validate search with CI, Windows build, labelled datasets (40k/200k), and architectural drawing positive/negative cases.
3. Check whether #32/#30/#22 are superseded before duplicating work.
4. Verify #35 visually in the Windows build.
5. Record exact branch, commit/PR, tests run, and remaining gaps after substantial work.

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
