# DupDit — Project State

_Last verified: 2026-12-24 (UTC)_

## Sources of truth
- GitHub source, branch heads and CI are authoritative for code and completion.
- Graphify is a navigation/index layer, not a substitute for checking the current GitHub source.
- This file tracks only project status and hand-off context; do not copy full chat history here.
- Mark work complete only when the relevant code/PR/CI or local acceptance test has been checked.

## Current repository snapshot
- Repository: `hieu-dz-vcl/DupDit`
- Default branch reported by Graphify: `main`
- Graphify: connected and queryable; 725 indexed graph nodes.
- Graphify Memory: no saved repository memories were returned at last check.
- Current plan limitation: Graphify Free indexes README.md only from repository documents; code graph remains available.

## Recent verified development
- GroupStore: mutable hash index and skip-unaffected-rebuild fast path landed in recent commits; randomized batch-mutation tests also landed.
- Scanner control: directory traversal and exact duplicate hashing were made cancellable; tests cover cancellation.
- Scan progress: reclaimable bytes are calculated and reported during scan progress and final summary.
- UI: bounded duplicate-image thumbnail preview implementation exists in recent commits.
- These entries describe recent commit history; they are not a claim that every open PR is merged or every release acceptance check has passed.

## Open pull requests observed
- #36 — Draft: multi-hash near-duplicate candidate retrieval (dHash + DCT pHash). Validation still required: CI, Windows build, labelled 40k/200k corpus benchmark, and architectural-drawing positive/negative evaluation.
- #35 — Draft: beige theme, 1.5x text, aligned result dividers.
- #32 — GroupStore member lookup index.
- #30 — M1e GroupStore invariants.
- #22 — 200 MiB image file limit.
- Re-check PR state before acting; this list is a snapshot, not a live status.

## Active focus / next work
1. Prioritize search quality. Inspect PR #36 and its implementation before changing anything; preserve the SPEC verifier gates. Candidate retrieval may broaden, but final duplicate decisions must still pass the existing verifier.
2. Verify #36 with CI and representative labelled datasets, including architectural drawings where false positives matter.
3. Check whether #32, #30 and #22 are superseded by merged commits or still need review/closure; do not duplicate their work.
4. Verify #35 visually in the runnable Windows build: beige palette, readable 1.5x text, full-width aligned separators.
5. After each substantial task, update this file with exact branch, commit/PR, tests run and remaining gaps.

## Working protocol
- Start each task by checking current branch/commit and relevant PR status.
- Use Graphify to locate only the relevant symbols/files; inspect current GitHub source before editing.
- Before code changes, recall Graphify Memory for the specific files/symbols; save only durable decisions and gotchas.
- Work on a focused branch; do not push unverified changes to `main`.
- Report exact files changed, branch/commit/PR, tests actually run, and anything not verified.
- If context is insufficient, state what is unknown instead of inferring completion.
