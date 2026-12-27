//! Image decoding and normalization.
//!
//! Every supported file is reduced to a 256×256 grayscale matrix (ADR-004) plus
//! the metadata the matcher needs. Decoders stream rows into AreaResizer
//! wherever the format allows, so peak memory does not grow with image size.
//!
//! | Format | Strategy |
//! |---|---|
//! | JPEG | reduced-IDCT (1/2, 1/4 or 1/8) before area resampling |
//! | PNG | row by row (interlaced PNG falls back to a budgeted full frame) |
//! | TIFF | one strip, or one row of tiles, at a time |
//! | WebP, BMP | full decode through the image crate, reserved from the budget |

pub mod chroma;
pub mod format;
pub mod gray;
mod jpeg;
pub mod memory;
pub mod meta;
pub mod orient;
mod png_stream;
mod raster;
pub mod resample;
mod tiff_stream;

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use thiserror::Error;

use crate::config::MAX_IMAGE_FILE_BYTES;

pub use chroma::{CHROMA_BYTES, ChromaSig};
pub use format::{ImageFormat, sniff};
pub use memory::{MemoryBudget, MemoryPermit};
pub use resample::{AreaResizer, ResampleError};

pub const GRAY_SIDE: usize = 256;
pub const GRAY_PIXELS: usize = GRAY_SIDE * GRAY_SIDE;
const FIXED_OVERHEAD_BYTES: u64 = 2 * 1024 * 1024;
const MAX_BUFFER_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("không đọc được file: {0}")]
    Io(#[from] std::io::Error),
    #[error("định dạng chưa được hỗ trợ: {0}")]
    Unsupported(String),
    #[error("file ảnh hỏng hoặc không hợp lệ: {0}")]
    Corrupt(String),
    #[error("decoder panic: {0}")]
    DecoderPanic(String),
    #[error("file size {size} bytes exceeds the hard limit of {limit} bytes (200 MiB)")]
    FileTooLarge { size: u64, limit: u64 },
}

impl From<ResampleError> for DecodeError {
    fn from(e: ResampleError) -> Self {
        DecodeError::Corrupt(e.to_string())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    pub has_exif: bool,
    pub gray256: Box<[u8; GRAY_PIXELS]>,
    /// Color signature; `None` for sources that do not provide one (TIFF).
    pub chroma: Option<ChromaSig>,
}

impl std::fmt::Debug for Decoded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Decoded")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("orientation", &self.orientation)
            .field("has_exif", &self.has_exif)
            .finish_non_exhaustive()
    }
}

pub(crate) struct Raw {
    pub width: u32,
    pub height: u32,
    pub gray: Box<[u8; GRAY_PIXELS]>,
    pub chroma: Option<chroma::ChromaAccumulator>,
}

impl Raw {
    pub(crate) fn from_resizer(
        resizer: AreaResizer,
        width: u32,
        height: u32,
    ) -> Result<Self, DecodeError> {
        Ok(Self {
            width,
            height,
            gray: Box::new(resizer.finish()?),
            chroma: None,
        })
    }

    pub(crate) fn with_chroma(mut self, chroma: chroma::ChromaAccumulator) -> Self {
        self.chroma = Some(chroma);
        self
    }
}

pub fn decode_file(path: &Path, budget: &MemoryBudget) -> Result<Decoded, DecodeError> {
    guard_decoder_panics(|| decode_file_unguarded(path, budget))
}

fn guard_decoder_panics<T>(
    decode: impl FnOnce() -> Result<T, DecodeError>,
) -> Result<T, DecodeError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(decode)).unwrap_or_else(|payload| {
        let detail = payload
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown decoder panic".to_owned());
        Err(DecodeError::DecoderPanic(detail))
    })
}

fn decode_file_unguarded(path: &Path, budget: &MemoryBudget) -> Result<Decoded, DecodeError> {
    let size = fs::metadata(path)?.len();
    if size > MAX_IMAGE_FILE_BYTES {
        return Err(DecodeError::FileTooLarge {
            size,
            limit: MAX_IMAGE_FILE_BYTES,
        });
    }
    let format = detect_format(path)?;

    let (raw, exif) = match format {
        ImageFormat::Jpeg => (jpeg::decode(path, budget)?, meta::read_for(format, path)),
        ImageFormat::Png => (
            png_stream::decode(path, budget)?,
            meta::read_for(format, path),
        ),
        ImageFormat::Tiff => tiff_stream::decode(path, budget)?,
        ImageFormat::Webp | ImageFormat::Bmp => (
            raster::decode(path, format, budget)?,
            meta::read_for(format, path),
        ),
        ImageFormat::Avif => {
            return Err(DecodeError::Unsupported(
                "AVIF chưa được bật (ADR-011)".to_owned(),
            ));
        }
    };

    let orientation = exif.orientation;
    let (width, height) = if orient::swaps_dimensions(orientation) {
        (raw.height, raw.width)
    } else {
        (raw.width, raw.height)
    };

    Ok(Decoded {
        width,
        height,
        orientation,
        has_exif: exif.has_exif,
        gray256: orient::apply(orientation, &raw.gray),
        chroma: raw.chroma.map(|acc| acc.finish(orientation)),
    })
}

fn detect_format(path: &Path) -> Result<ImageFormat, DecodeError> {
    let mut file = File::open(path)?;
    let mut header = [0u8; format::SNIFF_LEN];
    let mut filled = 0;
    while filled < header.len() {
        match file.read(&mut header[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    sniff(&header[..filled])
        .ok_or_else(|| DecodeError::Unsupported("không nhận ra định dạng ảnh".to_owned()))
}

fn too_large(what: &str) -> DecodeError {
    DecodeError::Unsupported(format!("{what} quá lớn để giải mã"))
}

/// Allocates a zero-filled buffer without panicking on allocation failure.
pub(crate) fn zeroed_buffer(len: usize, what: &str) -> Result<Vec<u8>, DecodeError> {
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(len).map_err(|error| {
        DecodeError::Unsupported(format!(
            "{what}: không cấp phát được bộ đệm {len} byte ({error})"
        ))
    })?;
    buffer.resize(len, 0);
    Ok(buffer)
}

#[cfg(test)]
mod allocation_tests {
    use super::*;

    #[test]
    fn allocation_failure_is_reported_instead_of_panicking() {
        assert!(matches!(
            zeroed_buffer(usize::MAX, "test buffer"),
            Err(DecodeError::Unsupported(_))
        ));
    }
}

#[cfg(test)]
mod format_hash_acceptance_tests {
    use super::*;
    use crate::hash::{dhash64, dhash256};
    use dupdit_testkit::synth::{
        generate_gray16, generate_photo, save_bmp, save_jpeg, save_png, save_tiff_gray16, save_webp,
    };
    use tempfile::tempdir;

    #[test]
    fn supported_raster_formats_decode_and_hash_deterministically() {
        let dir = tempdir().unwrap();
        let photo = generate_photo(640, 480, 0xD0_01);
        let gray16 = generate_gray16(640, 480, 0xD0_02);

        let jpeg = dir.path().join("sample.jpg");
        let png = dir.path().join("sample.png");
        let webp = dir.path().join("sample.webp");
        let bmp = dir.path().join("sample.bmp");
        let tiff = dir.path().join("sample.tif");
        save_jpeg(&jpeg, &photo, 92);
        save_png(&png, &photo);
        save_webp(&webp, &photo);
        save_bmp(&bmp, &photo);
        save_tiff_gray16(&tiff, &gray16);

        let budget = MemoryBudget::new(64 * 1024 * 1024);
        for path in [&jpeg, &png, &webp, &bmp, &tiff] {
            let first = decode_file(path, &budget)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert_eq!(
                (first.width, first.height),
                (640, 480),
                "{}",
                path.display()
            );

            let hash64 = dhash64(&first.gray256);
            let hash256 = dhash256(&first.gray256);
            let second = decode_file(path, &budget)
                .unwrap_or_else(|error| panic!("second decode {}: {error}", path.display()));
            assert_eq!(hash64, dhash64(&second.gray256), "{}", path.display());
            assert_eq!(hash256, dhash256(&second.gray256), "{}", path.display());
            assert_eq!(
                budget.used_bytes(),
                0,
                "permit leaked for {}",
                path.display()
            );
        }
    }

    #[test]
    fn decoder_panic_is_distinct_and_next_file_still_decodes() {
        let dir = tempdir().unwrap();
        let good = dir.path().join("good.png");
        let photo = dupdit_testkit::synth::generate_photo(320, 240, 0xD0_19);
        dupdit_testkit::synth::save_png(&good, &photo);
        let panic_result = guard_decoder_panics(|| -> Result<(), DecodeError> {
            panic!("decoder fixture panic");
        });
        assert!(matches!(
            panic_result,
            Err(DecodeError::DecoderPanic(message)) if message.contains("decoder fixture panic")
        ));
        let budget = MemoryBudget::new(32 * 1024 * 1024);
        assert!(decode_file(&good, &budget).is_ok());
        assert_eq!(budget.used_bytes(), 0);
    }

    #[test]
    fn direct_decode_rejects_sparse_file_over_200_mib_before_sniffing() {
        use std::fs::OpenOptions;
        let dir = tempdir().unwrap();
        let oversized = dir.path().join("too-large.jpg");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&oversized)
            .unwrap()
            .set_len(MAX_IMAGE_FILE_BYTES + 1)
            .unwrap();
        let budget = MemoryBudget::new(8 * 1024 * 1024);
        assert!(matches!(
            decode_file(&oversized, &budget),
            Err(DecodeError::FileTooLarge { .. })
        ));
        assert_eq!(budget.used_bytes(), 0);
    }

    #[test]
    fn truncated_and_unrecognized_images_return_errors_without_panicking() {
        let dir = tempdir().unwrap();
        let truncated = dir.path().join("truncated.jpg");
        let unknown = dir.path().join("unknown.bin");
        std::fs::write(&truncated, [0xFF, 0xD8, 0xFF, 0xE0, 0x00]).unwrap();
        std::fs::write(&unknown, b"not an image").unwrap();

        let budget = MemoryBudget::new(8 * 1024 * 1024);
        assert!(decode_file(&truncated, &budget).is_err());
        assert!(decode_file(&unknown, &budget).is_err());
        assert_eq!(budget.used_bytes(), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "139 MP timing and RSS benchmark"]
    fn m1c_sparse_png_139mp_benchmark() {
        const BENCH_PATH_ENV: &str = "DUPDIT_M1C_BENCH_PATH";
        const BENCH_GENERATION_MS_ENV: &str = "DUPDIT_M1C_BENCH_GENERATION_MS";

        use std::time::Instant;

        use dupdit_testkit::synth::save_huge_sparse_png;

        fn peak_rss_kib() -> Option<u64> {
            let status = std::fs::read_to_string("/proc/self/status").ok()?;
            status.lines().find_map(|line| {
                let value = line.strip_prefix("VmHWM:")?.split_whitespace().next()?;
                value.parse().ok()
            })
        }

        if let Some(path) = std::env::var_os(BENCH_PATH_ENV) {
            let path = std::path::PathBuf::from(path);
            let generation_ms = std::env::var(BENCH_GENERATION_MS_ENV)
                .unwrap()
                .parse::<u128>()
                .unwrap();
            let budget = MemoryBudget::new(256 * 1024 * 1024);
            let decode_started = Instant::now();
            let decoded = decode_file(&path, &budget).unwrap();
            let decode_time = decode_started.elapsed();
            let hash_started = Instant::now();
            let hash64 = dhash64(&decoded.gray256);
            let hash256 = dhash256(&decoded.gray256);
            let hash_time = hash_started.elapsed();

            assert_eq!((decoded.width, decoded.height), (11_800, 11_800));
            assert_eq!(budget.used_bytes(), 0);
            eprintln!(
                "M1C_BENCH width=11800 height=11800 pixels=139240000 generation_ms={generation_ms} decode_ms={} hash_ms={} peak_rss_kib={:?} budget_limit_bytes={} dhash64={hash64:016x} dhash256={}",
                decode_time.as_millis(),
                hash_time.as_millis(),
                peak_rss_kib(),
                budget.limit_bytes(),
                hash256
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
            );
            return;
        }

        let dir = tempdir().unwrap();
        let path = dir.path().join("synthetic-139mp.png");
        let started = Instant::now();
        save_huge_sparse_png(&path, 11_800, 11_800).unwrap();
        let generation = started.elapsed();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "decode::format_hash_acceptance_tests::m1c_sparse_png_139mp_benchmark",
                "--ignored",
                "--nocapture",
            ])
            .env(BENCH_PATH_ENV, &path)
            .env(BENCH_GENERATION_MS_ENV, generation.as_millis().to_string())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let output_text = format!("{stdout}{stderr}");
        assert!(
            output.status.success(),
            "benchmark subprocess failed:\n{output_text}"
        );
        assert!(
            output_text.contains("M1C_BENCH"),
            "benchmark result missing:\n{output_text}"
        );
        eprintln!("{output_text}");
    }
}
