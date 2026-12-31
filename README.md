# DupDit

[![CI](https://github.com/hieu-dz-vcl/DupDit/actions/workflows/ci.yml/badge.svg)](https://github.com/hieu-dz-vcl/DupDit/actions/workflows/ci.yml)

**Find different versions of the same image — even after recompression, resizing, or format conversion.**

DupDit is a Windows desktop application for finding versions of the same image after upload, download, recompression, resizing, or format conversion. It helps identify the highest-quality version that remains in a large photo collection.

> **Development status:** The desktop app and CLI use the pHash candidate + SSIM verification pipeline. Matching thresholds are still provisional and have not been validated on a representative, labelled real-world dataset. File actions are implemented, but should first be tested on disposable folders.

## What DupDit is designed to find

- The same image saved in different formats, such as JPEG, PNG, WebP, or BMP.
- The same image recompressed at a lower JPEG quality.
- The same image resized or downscaled to a smaller resolution.
- Versions whose metadata or filenames differ.

DupDit is **not** intended to find images that merely look alike. Crops, watermarks, added text, deliberate color changes, and other content edits are outside the current matching scope.

## Current capabilities

| Capability | Status |
|---|---|
| Windows desktop application (Rust + egui) | Implemented |
| Select multiple folders and drag-and-drop folders | Implemented |
| Background scan with progress and cooperative cancellation | Implemented |
| pHash candidate matching followed by SSIM verification | Implemented; thresholds provisional |
| Reference-based grouping without transitive chaining | Implemented |
| Image previews and grouped results | Implemented; results appear after matching completes |
| SQLite cache for normalized image data | Integrated into desktop scans |
| Copy, Move, and permanent Delete | Implemented with confirmation and file-snapshot checks |
| Windows Recycle Bin / Trash | Implemented in the platform layer but disabled until verified on a real machine; the GUI disables the action |
| CLI `scan` using pHash + SSIM, optional CSV export | Implemented |
| Labelled real-world benchmark and calibrated thresholds | Not yet complete |
| Windows IME, font, and large-list manual acceptance | Requires Windows testing |

Do not use current matching results as the sole basis for irreversible deletion. Start by testing file actions on a disposable folder.

## How matching works

1. **Decode and normalize** images into a consistent representation.
2. **Find candidates** using perceptual hashing (pHash).
3. **Verify candidates** using structural similarity (SSIM).
4. **Build groups** by comparing each member directly with the group's reference image, rather than chaining pairwise matches.

The matching direction is recorded in [ADR-020](docs/DECISIONS.md#adr-020-matching-tập-trung-tìm-các-phiên-bản-của-cùng-một-ảnh-bằng-phash--ssim). Thresholds remain provisional until they are evaluated on positive image variants and hard-negative pairs. Acceptance metrics include candidate recall, final recall, and hard-negative false-positive rate.

## Getting started

### Requirements

- Windows 10 or 11, 64-bit, for the desktop application.
- Rust stable toolchain with `rustfmt` and `clippy` for building from source.

### Run the desktop app from source

Clone the repository and launch the application:

```powershell
git clone https://github.com/hieu-dz-vcl/DupDit.git
cd DupDit
cargo run --release -p dupdit-app
```

### Run a scan from the CLI

```powershell
cargo run --release -p dupdit-cli -- scan "D:\Photos" "E:\Backup" --csv "results.csv"
```

The CLI scan reads source images and creates the CSV only if the destination file does not already exist. It writes skipped-file details to `skipped.txt` in the current working directory. The desktop app stores `cache.db` beside its executable; the cache is optional and can be rebuilt.

### Run workspace checks

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

A Windows x64 executable is built by the [CI workflow](.github/workflows/ci.yml). Tagged builds are configured to publish a GitHub Release; check the [Releases page](https://github.com/hieu-dz-vcl/DupDit/releases) for published downloads.

## Project structure

| Crate | Responsibility |
|---|---|
| `dupdit-core` | Image decoding, normalization, pHash + SSIM matching, grouping, cache, file operations, and shared types |
| `dupdit-app` | Native desktop interface built with egui/eframe |
| `dupdit-cli` | CLI scan and earlier exact/benchmark utilities |
| `dupdit-testkit` | Synthetic image fixtures and filesystem test utilities |

The `exact` command and parts of the old dHash implementation are legacy utilities, not a second product matching mode. The supported version-matching flow is pHash candidate retrieval followed by SSIM verification.

## Documentation

- [Project status](docs/STATUS.md) — implemented work, known limitations, and next steps.
- [Product specification](docs/SPEC.md) — product scope and acceptance requirements.
- [Architecture](docs/ARCHITECTURE.md) — components, data flow, and resource constraints.
- [Roadmap](docs/ROADMAP.md) — milestones and completion criteria.
- [Architecture decisions](docs/DECISIONS.md) — rationale and superseded approaches.
- [Benchmark guide](docs/BENCH.md) — current benchmark coverage and results.
- [Real-image benchmark protocol](docs/benchmark/near_duplicate_search.md) — private labelled-dataset workflow.
- [Windows UI checklist](docs/WINDOWS-UI-CHECKLIST.md) — manual checks that require Windows.
- [Third-party notices](docs/THIRD_PARTY_NOTICES.md) — reused code notices.

## Safety and limitations

- Scanning does not modify source images. The desktop cache and skipped-file log are separate application outputs.
- Copy, Move, and permanent Delete require an explicit confirmation.
- Windows Recycle Bin / Trash is not enabled yet; Delete does not move files to the Recycle Bin.
- Before acting, the app checks that each selected file is still a regular file with the scanned size and modification time.
- Destination name collisions are handled without intentionally overwriting existing files.
- Matching thresholds have not been calibrated on a representative real-world corpus.
- Windows-specific behavior, including Vietnamese text input and UI responsiveness, still requires manual testing on Windows.

## Contributing

Before making a change, read [Project status](docs/STATUS.md), [Architecture](docs/ARCHITECTURE.md), and the relevant decision records. Keep changes focused and include regression tests for matching, decoding, or filesystem behavior where practical.

Please open an issue before starting a substantial feature so its scope and acceptance criteria can be agreed upon.

## License

A repository-level license has not yet been published. The workspace manifests currently declare `MIT OR Apache-2.0`; do not assume that this constitutes a complete license grant until the corresponding license files are added.
