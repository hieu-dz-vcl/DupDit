# Near-duplicate search benchmark

Status: benchmark protocol and empty manifest templates. No image corpus or labels are committed.

## Purpose

Compare the current dHash64 candidate path with the experimental dHash64 OR pHash64 path without changing production matching rules. The benchmark must answer two separate questions:

1. Does candidate retrieval find more known positive pairs?
2. After the unchanged verifier runs, are more positives accepted without admitting hard negatives?

Do not use synthetic-only results to select production thresholds.

## Dataset design

Build a private, locally stored corpus. Keep image bytes out of Git; commit only anonymized manifests and aggregate results. Use stable random IDs (not original filenames or absolute paths).

Include these labelled pair families:

| Label | Pair families | Expected outcome |
|---|---|---|
| positive | Same source image resized, recompressed, converted between supported formats, mild brightness/contrast change, small crop/scan variation, small edit that preserves the same underlying image | Same image / near duplicate |
| hard_negative | Different images with similar composition, framing, dominant colors, textures, repeated patterns, or layout but different underlying content; unrelated images with similar visual statistics | Must remain separate |
| easy_negative | Clearly unrelated images | Must remain separate |
| uncertain | Ambiguous revisions or insufficient provenance | Exclude from headline metrics |

Important: two visually similar images with materially different content are hard negatives even when their framing, layout, or repeated visual elements match. Do not label them positive merely because they look similar.

### Split policy

Split by originating project/source collection, not by individual pair. All variants of one source image and all pairs derived from one project must stay in the same split. Recommended split: 60% development, 20% validation, 20% held-out test. Freeze test labels before tuning.

Target a representative 40k-image run first, then 200k. Preserve the natural class imbalance; report positive and hard-negative counts explicitly. If the private corpus is smaller, report the actual size rather than extrapolating.

## Manifest format

Use UTF-8 CSV. Paths must be relative to a local corpus root and must not contain user names, machine names, or absolute paths.

- `images.csv`: one row per image. Required columns: `image_id,relative_path,sha256,width,height,format,source_project_id,source_image_id,variant_family,split`.
- `pairs.csv`: one row per labelled pair. Required columns: `pair_id,left_image_id,right_image_id,label,case_family,split,annotation_note`.

Allowed pair labels: `positive`, `hard_negative`, `easy_negative`, `uncertain`.
Allowed split values: `development`, `validation`, `test`.

Do not store original filenames in annotation notes. Keep the mapping from anonymized IDs to original files locally and separately.

## Compared configurations

Run the same image bytes, decode settings, thresholds and machine for each configuration:

A. dHash64 only, current candidate radius.
B. dHash64 OR pHash64, same radius on each channel (experimental PR #36).
C. Optional diagnostic oracle: brute-force dHash64 pair enumeration on a manageable subset, to validate candidate-index recall and catch index implementation errors.

Do not alter the SPEC verifier gates during this comparison. Record the exact commit SHA, build profile, config values and dataset manifest hash for every run.

## Metrics

Report metrics separately for each split and pair family:

- Candidate recall = labelled positive pairs retrieved by candidate generation / all labelled positive pairs.
- Final recall = labelled positive pairs accepted by the unchanged verifier / all labelled positive pairs.
- Hard-negative false-positive rate = hard-negative pairs accepted by verifier / all labelled hard-negative pairs.
- Easy-negative false-positive rate, separately.
- Candidate pair count and candidate pairs per image.
- Verification count, elapsed scan time, decode/hash time, candidate-search time, verification time, peak RSS.
- For grouping: pairwise precision/recall and explicit count of invalid group merges, split errors and transitive-only memberships.

Never report candidate recall as final matching recall. Include raw confusion-matrix counts (TP, FP, FN, TN), not percentages alone. Report p50/p95 latency where meaningful.

## Acceptance gates

1. No regression in candidate recall on the held-out positive set.
2. Any claimed recall gain must be accompanied by hard-negative false-positive rate and candidate-volume changes.
3. No accepted pair may violate the current verifier rules.
4. The hard-negative set must have zero false-positive merges for release acceptance. Investigate every failure; do not hide it in an aggregate score.
5. Grouping must remain reference-based, not transitive. Validate the final reference and membership set, not just pairwise candidate counts.
6. Record repeat-run variance and peak memory. The 200k run must remain within the product memory budget.

These are release gates, not a claim that current code already passes them.

## Annotation quality

Each positive/hard-negative pair should have a documented provenance and a clear reason for its label. Have a second reviewer independently inspect all hard negatives and a sample of positives. Resolve disagreements before freezing the test split. Keep uncertain pairs out of headline metrics.

## Run report template

For every run record:

- Date and machine CPU/RAM/OS
- Commit SHA and dirty/clean state
- Dataset manifest SHA-256 and split
- Number of images, positive pairs, hard negatives and easy negatives
- Configuration and all thresholds
- TP / FP / FN / TN
- Candidate recall, final recall, hard-negative FPR
- Candidate count, verification count, elapsed time, peak RSS
- Failed examples by anonymized pair ID and failure reason
- Decision: reject / investigate / eligible for further validation

## Current limitation

The repository does not contain the private labelled image corpus. This protocol creates a reproducible evaluation contract, but no benchmark score can be produced until the user supplies or assembles the local corpus and annotations.
