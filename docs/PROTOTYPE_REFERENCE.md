# Python prototype audit

This document records what was learned from the user's working (but slow) Python preview tools: `scan_dup_300gb.py` and `serve_review.py`.

The prototype is a behavioral reference, not an implementation specification. Port an idea only when it improves DupDit's measured speed, memory use, correctness, or review workflow.

## Findings and decisions

| Prototype behavior | DupDit status | Decision |
|---|---|---|
| Walk image extensions, skip common cache/system directories, avoid nested-root duplicates and symlinks | Already covered by the Rust walker/config | Keep Rust; do not port Python traversal. |
| JPEG `draft()` then grayscale/reduce | Rust JPEG decoder already requests reduced-IDCT output and streams rows into the area resizer | Keep Rust. Benchmark decoder changes first; Pillow `draft()` is JPEG-specific. |
| Grayscale normalization, alpha over white, 16-bit narrowing, EXIF orientation | Rust has row conversion, streaming PNG/TIFF, 16-bit handling, alpha-over-white, and post-resample EXIF transforms | Preserve semantics; expand cross-format golden tests when needed. |
| dHash 8x8 and 16x16 | Rust computes 64-bit and 256-bit dHash from canonical 256x256 grayscale | Do not mix Python hashes with Rust cache values; pipelines differ. Any hash change requires `HASH_VERSION` bump and corpus validation. |
| Same-size prefilter then full-file SHA-256 | Rust exact matching groups by size and streams BLAKE3 | Keep BLAKE3; no reason to switch digest just to imitate Python. |
| 256x256 thumbnail and per-cell absolute-difference check | Rust verifier already uses normalized grayscale and configurable block threshold | Keep the concept; measure precision/recall before changing thresholds. |
| Quality gate before marking similar image DROP | Rust has centralized deterministic ranking and reference-based grouping | Treat Python size/EXIF heuristics as candidate policy, not correctness rule; test before adopting. |
| Compare every DROP directly with KEEP, not transitively | Already an explicit grouping invariant with tests | Preserve. |
| SQLite resume cache keyed by path, size and mtime | Rust already has a versioned SQLite cache | Keep Rust cache and hash-version invalidation; test file replacement and timestamp edge cases. |
| Submit all images to a thread pool, then consume futures | Unbounded submission can retain many futures and image buffers | Do not port. Keep bounded queues and shared byte-based memory budget. |
| Review filters, KEEP/DROP comparison, pagination, tick/export list | Useful behavior in `serve_review.py` | Use as UX reference in native app; no Python runtime dependency. |
| Review server only serves paths listed in result CSV | Useful local-access restriction | Preserve allow-list principle if a local preview server is ever introduced. |

## Important algorithm differences

- Python hashes the Pillow grayscale image after its own resize/reduce path. Rust hashes `gray256` from the canonical area-resampling pipeline. Equal-looking images do not imply equal hash bit patterns.
- Python's similar-image path adds a quality gate (lower pixel area, substantially smaller file, or missing EXIF). This may reduce unwanted suggestions but can hide valid duplicates. Rust ranking/grouping remains authoritative until a labeled corpus proves a better policy.
- Python computes exact SHA-256 only among same-size files. Rust's same-size prefilter plus streaming BLAKE3 provides the same exact-byte identity property with a different digest.
- Python stores compressed 256x256 thumbnails in SQLite and has an LRU decompression cache. DupDit stores a canonical grayscale buffer with its own cache format and memory budget. Do not add a second thumbnail cache without measuring disk footprint and peak RSS.

## Benchmark gates before changing Rust

For any proposed decoder, hash, matcher, or cache change, compare baseline and candidate on the same corpus:

1. Wall time split into walk, exact hashing, decode, perceptual hash, matching/verification, and cache I/O.
2. Peak RSS and maximum memory-budget usage, including very large images.
3. Number of exact groups, near-duplicate groups, KEEP/DROP pairs, and skipped files.
4. Precision/recall against manually labeled pairs, including EXIF rotations, alpha, 16-bit, resized/recompressed images, varied photographic and graphic content, and unrelated images with similar visual layouts.
5. Repeat-scan time with a warm cache.

Do not claim a performance improvement from code inspection alone. Record measured results in `docs/BENCH.md` and bump `HASH_VERSION` whenever normalized pixels or hash semantics change.