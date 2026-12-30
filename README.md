# DupDit

[![CI](https://github.com/hieu-dz-vcl/DupDit/actions/workflows/ci.yml/badge.svg)](https://github.com/hieu-dz-vcl/DupDit/actions/workflows/ci.yml)

**Find different versions of the same image — even after recompression, resizing, or format conversion.**

DupDit is a Windows desktop application for finding copies of an image that have changed during upload, download, or storage across different platforms. It is designed to help you identify the best-quality version that still exists in a large photo collection.

> **Development status:** Early development. The desktop app has a working pHash + SSIM matching path, but matching thresholds are provisional and have not yet been validated against a representative, labelled real-world dataset. File-management actions are not available yet.

## What DupDit is designed to find

- The same image saved in different formats, such as JPEG, PNG, WebP, or BMP.
- The same image recompressed at a lower JPEG quality.
- The same image resized or downscaled to a smaller resolution.
- Versions whose metadata or filenames differ.

DupDit is **not** intended to find images that merely look alike. Crops, watermarks, added text, deliberate color changes, and other content edits are outside the current matching scope.

## Current capabilities

| Capability | Status |
|---|---|
| Windows desktop application (Rust + egui) | Available |
| Select multiple folders or drag and drop folders | Available |
| Background scanning | Available |
| pHash candidate matching followed by SSIM verification in the desktop scan path | Implemented; thresholds provisional |
| Group versions against a reference image (no transitive grouping) | Implemented in the matching core |
| Image previews and grouped results | Available |
| SQLite scan cache | Core component available; not yet integrated into the desktop matching path |
| Live result streaming while scanning | Not yet available; results are published after matching completes |
| Delete, move, and copy actions | Not available; UI controls are disabled |
| Validated matching thresholds and real-world benchmark | In progress |
| Portable Windows release | CI can build an executable; tagged release packaging is configured |

The project is not yet ready for production use. In particular, do not use current matching results as the sole basis for deleting files.

## How matching works

The intended pipeline is:

1. **Decode and normalize** images into a consistent representation.
2. **Find candidates** using perceptual hashing (pHash).
3. **Verify candidates** using structural similarity (SSIM).
4. **Build groups** by comparing each member directly with the group's reference image, rather than chaining pairwise matches.

The matching direction is recorded in [ADR-020](docs/DECISIONS.md#adr-020-matching-tập-trung-tìm-các-phiên-bản-của-cùng-một-ảnh-bằng-phash--ssim). Thresholds remain provisional until they are evaluated on positive image variants and hard negative pairs. The project tracks candidate recall, final recall, and false-positive rate as acceptance metrics.

## Getting started

### Requirements

- Windows 10 or 11, 64-bit, for the desktop application.
- Rust stable toolchain with \`rustfmt\` and \`clippy\` for building from source.

### Run from source

Clone the repository and launch the desktop application:

\`\`\`bash
git clone https://github.com/hieu-dz-vcl/DupDit.git
cd DupDit
cargo run --release -p dupdit-app
\`\`\`

To run the workspace checks:

\`\`\`bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
\`\`\`

A Windows x64 executable is also built by the [CI workflow](.github/workflows/ci.yml). Tagged builds are configured to publish a GitHub Release; check the [Releases page](https://github.com/hieu-dz-vcl/DupDit/releases) for published downloads.

## Project structure

This repository is a Rust workspace:

| Crate | Responsibility |
|---|---|
| \`dupdit-core\` | Image decoding, normalization, matching, grouping, caching, scanning, and shared types |
| \`dupdit-app\` | Native desktop interface built with egui/eframe |
| \`dupdit-cli\` | Command-line tools and early scan/benchmark harnesses |
| \`dupdit-testkit\` | Synthetic image fixtures and filesystem test utilities |

The CLI still contains legacy exact/dHash-based paths. The desktop matching path uses pHash + SSIM; the remaining scanner and CLI integration work is tracked separately. Do not interpret legacy CLI output as the final product matching behavior.

## Documentation

- [Project status](docs/STATUS.md) — implemented work, known limitations, and next steps.
- [Product specification](docs/SPEC.md) — product scope and acceptance requirements.
- [Architecture](docs/ARCHITECTURE.md) — components, data flow, and resource constraints.
- [Roadmap](docs/ROADMAP.md) — milestones and completion criteria.
- [Architecture decisions](docs/DECISIONS.md) — rationale and superseded approaches.
- [Benchmark guide](docs/BENCH.md) — current benchmark coverage and results.
- [Windows UI checklist](docs/WINDOWS-UI-CHECKLIST.md) — manual checks that require Windows.
- [Third-party notices](docs/THIRD_PARTY_NOTICES.md) — reused code notices.

## Safety and limitations

- Scanning does not modify source images.
- Delete, move, and copy are not implemented; their interface controls remain disabled.
- Unreadable or unsupported files are skipped and reported.
- Matching thresholds have not been calibrated on a representative real-world corpus.
- Windows-specific behavior, including Vietnamese text input and UI responsiveness, still requires manual testing on Windows.

## Contributing

The project is under active development. Before making a change, read [Project status](docs/STATUS.md), [Architecture](docs/ARCHITECTURE.md), and the relevant decision records. Keep changes focused and include regression tests for matching, decoding, or filesystem behavior where practical.

Please open an issue before starting a substantial feature so its scope and acceptance criteria can be agreed upon.

## License

A repository-level license has not yet been published. The workspace manifests currently declare \`MIT OR Apache-2.0\`; do not assume that this constitutes a complete license grant until the corresponding license files are added.
