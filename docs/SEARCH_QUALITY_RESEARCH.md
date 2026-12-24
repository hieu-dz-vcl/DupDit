# Search quality research: near-duplicate image matching

Date: 2026-12-24
Target: DupDit SPEC §5.2–§5.6

## Problem statement

The current matcher has a single candidate signal: 64-bit dHash with a Hamming radius (default 10). A candidate is then accepted only when all three existing verifier gates pass: aspect ratio, 256-bit dHash distance, and maximum local grayscale-block difference.

This is deliberately conservative, but it has a blind spot: dHash primarily describes local horizontal intensity transitions. It can miss visually identical or edited images when the resize/re-encode/brightness/contrast transformation moves the 64-bit dHash outside the configured radius. Making the radius much larger is not a safe fix: it expands candidate volume and increases false-positive pressure on sparse drawings.

## Repositories reviewed

| Repository | Useful material | Why not copy wholesale |
|---|---|---|
| [themankindproject/imgfprint-rs](https://github.com/themankindproject/imgfprint-rs) | MIT; multi-hash fingerprinting (aHash, pHash, dHash), block hashes, SIMD resize, batch APIs | Its normal fingerprinting path decodes images itself and documents an 8192px safety cap. DupDit must retain its streaming/large-image decode path and its own normalized 256×256 grayscale input. Semantic embeddings are unnecessary for this duplicate-finding use case. |
| [nicolasleal570/duosift](https://github.com/nicolasleal570/duosift) | Rust desktop app; BLAKE3 exact matching, dHash + BK-tree candidate search, background scan and undoable deletion | Similar architecture, but its perceptual candidate method is still essentially one hash family. It is macOS/Tauri/React, unlike DupDit's Windows native egui target. |
| [dkautomation23/imgdupe](https://github.com/dkautomation23/imgdupe) | Rust CLI; reproducible synthetic benchmark, explicit complete-linkage grouping, real-folder benchmark | Uses dHash only and O(n²) grouping over unique hashes; unsuitable as the production matcher/index for a larger Windows app. |
| [danielsimonjr/image-dedup](https://github.com/danielsimonjr/image-dedup) | pHash candidate search followed by SSIM verification; safe Recycle Bin handling | Uses Union-Find grouping, which conflicts with DupDit's non-transitive reference-based grouping rule. Its decoder also skips very large images. |
| [BenBarker/image_dups_rust](https://github.com/BenBarker/image_dups_rust) | Small Rust example using image_hasher and Rayon | Archived and too small to supply a robust production pipeline. |

## Recommended direction

Do not replace DupDit's decoder, cache, verifier, or grouping rules with another application. Reuse narrowly-scoped algorithms only after checking their license and adapting them to DupDit's normalized image buffer.

Implement a second independent candidate fingerprint from the already-produced 256×256 grayscale buffer:

1. Keep dHash64 as candidate channel A.
2. Add a 64-bit pHash (DCT low-frequency coefficients) as candidate channel B.
3. Generate the union of candidates found by either channel. Deduplicate candidate pairs before verification.
4. Keep the current three verifier gates as the initial safety baseline. Measure recall and false-positive behavior before changing any acceptance threshold.
5. Keep grouping exactly as SPEC §5.6: compare every member directly with the selected reference; never use transitive/Union-Find clustering.
6. Version the cache schema/hash version when the new fingerprint is introduced. Old cached rows must not be treated as if they contain the new hash.

Why this direction: pHash captures low-frequency image structure, complementing dHash's local gradient signal. Computing it from the existing 256×256 normalized grayscale buffer avoids a second file read or a second full-resolution decode. It also avoids the 8192px input cap and format limitations of adopting an external decoder-oriented SDK.

## Required evaluation before enabling by default

Build a deterministic benchmark corpus containing:
- byte-identical copies;
- same pixels re-encoded as JPEG/PNG/WebP;
- resize and recompression at several scales/qualities;
- mild brightness/contrast changes;
- watermarks and small overlays;
- architectural drawings with sparse lines and shared title blocks but different drawing contents;
- unrelated photographs with similar color/layout;
- rotated/cropped examples, labelled separately because current SPEC says they are not required matches.

For every pair, record dHash distance, pHash distance, verifier outcome, and final group assignment. Compare:
- current dHash-only candidate generation;
- dHash OR pHash candidate generation;
- candidate counts and runtime at 40k and 200k images.

Acceptance criteria:
- no regression in the existing SPEC §10 cases;
- no candidate pair silently dropped due to a candidate-index cap;
- no new false-positive group among the sparse-drawing negative corpus;
- candidate recall improves on the transformed-positive corpus;
- memory stays bounded and the large-image decoder remains unchanged.

## Important caveat

Adding pHash to candidate generation alone cannot recover a pair that the current dHash-based verifier rejects. The evaluation must report this separately. If that is the dominant failure, the next experiment should be a configurable multi-signal verifier (pHash distance plus the existing local-block gate), not simply a larger dHash threshold. Any verifier change needs a separately reviewed threshold calibration and must preserve the sparse-drawing safeguards.

## Source licenses

- imgfprint-rs: MIT. If source code is copied/adapted, retain the required copyright and license notice in `docs/THIRD_PARTY_NOTICES.md`.
- imgdupe: MIT (per repository README).
- image-dedup: MIT (per repository README).
- image_dups_rust: no license identified in the inspected Cargo manifest; do not copy code unless its repository license is verified.


## Implementation status (branch `research/search-quality-multihash`)

- [x] Implemented `hash::phash64`: 32×32 downsample, separable low-frequency DCT, median threshold; deterministic/brightness/structure unit tests included.
- [x] Added `phash64` to `CachedFile` and SQLite `files`; bumped `SCHEMA_VERSION` and `HASH_VERSION` to 2 so old cached rows are invalidated rather than misread.
- [x] Added a second BK-tree candidate channel and union/deduplication with dHash64. `GroupStore` now tracks active dHash and pHash fingerprints, including removals/replacements.
- [x] Kept the SPEC verifier unchanged: aspect ratio, dHash256, and local block difference remain mandatory. pHash is candidate generation only; it cannot independently accept a pair.
- [x] Extended the CLI benchmark to compute pHash and count the deduplicated dHash64 OR pHash64 candidate union without retaining the full pair list.
- [ ] Run `cargo fmt --all -- --check` and `cargo test --workspace` on CI; no successful test result has been confirmed yet.
- [ ] Run the benchmark against labelled 40k and 200k real-image corpora. The CLI can now measure candidate counts and timings, but the required corpus is not available in this session.
- [ ] Evaluate sparse architectural drawing positives/negatives and transformed-photo pairs. Existing verifier thresholds remain unchanged until this evaluation is complete.

### Safety and interpretation

This branch deliberately changes only candidate recall, not the acceptance rule. A pHash-only candidate still has to pass all three existing SPEC gates, including dHash256. This limits false-positive risk but also means pHash will not rescue pairs that fail the dHash256 verifier. The benchmark must report candidate recall separately from final accepted matches.

The benchmark command must be run on the same labelled corpus for both the main branch and this branch. Record image count, format mix, candidate pair count, elapsed decode/hash/match time, peak RSS, and final accepted groups. Do not mark the change production-ready based on synthetic random hashes or a green compile alone.
