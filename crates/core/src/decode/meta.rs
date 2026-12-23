//! EXIF metadata needed by DupDit: Orientation and the `has_exif` flag.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use exif::{In, Reader, Tag};

use super::format::ImageFormat;
use super::orient;

/// Largest `eXIf` PNG chunk accepted; anything bigger is treated as absent.
const MAX_PNG_EXIF_BYTES: usize = 1024 * 1024;

/// Metadata extracted from EXIF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExifMeta {
    /// EXIF Orientation, always within `1..=8`.
    pub orientation: u8,
    /// True when Make, Model or DateTimeOriginal is present.
    pub has_exif: bool,
}

impl Default for ExifMeta {
    fn default() -> Self {
        Self {
            orientation: orient::ORIENTATION_NORMAL,
            has_exif: false,
        }
    }
}

/// Reads EXIF for formats whose metadata lives outside the pixel decoder.
///
/// TIFF is handled by the TIFF decoder itself (the EXIF reader would load the
/// whole file into memory), and BMP/AVIF carry no EXIF we use.
pub fn read_for(format: ImageFormat, path: &Path) -> ExifMeta {
    match format {
        ImageFormat::Png => read_png(path),
        ImageFormat::Jpeg | ImageFormat::Webp => read_container(path),
        ImageFormat::Tiff | ImageFormat::Bmp | ImageFormat::Avif => ExifMeta::default(),
    }
}

/// Reads the `eXIf` chunk of a PNG by hopping over chunks with `seek`.
///
/// Only chunks before the first `IDAT` are inspected, so a large PNG is never
/// read through just to look for metadata. An `eXIf` chunk placed after the
/// image data is therefore ignored.
fn read_png(path: &Path) -> ExifMeta {
    scan_png_exif(path).unwrap_or_default()
}

fn scan_png_exif(path: &Path) -> Option<ExifMeta> {
    let mut reader = BufReader::new(File::open(path).ok()?);
    let mut signature = [0u8; 8];
    reader.read_exact(&mut signature).ok()?;

    loop {
        let mut header = [0u8; 8];
        reader.read_exact(&mut header).ok()?;
        let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        match &header[4..8] {
            b"IDAT" | b"IEND" => return None,
            b"eXIf" => {
                if len > MAX_PNG_EXIF_BYTES {
                    return None;
                }
                let mut data = vec![0u8; len];
                reader.read_exact(&mut data).ok()?;
                return Reader::new().read_raw(data).ok().map(|e| from_exif(&e));
            }
            _ => {
                // Chunk data plus the 4-byte CRC.
                reader.seek_relative(i64::try_from(len).ok()? + 4).ok()?;
            }
        }
    }
}

/// Reads EXIF from a JPEG or WebP container.
///
/// Missing or malformed EXIF is not an error: the result is simply the default
/// (no EXIF, normal orientation).
pub fn read_container(path: &Path) -> ExifMeta {
    let Ok(file) = File::open(path) else {
        return ExifMeta::default();
    };
    match Reader::new().read_from_container(&mut BufReader::new(file)) {
        Ok(exif) => from_exif(&exif),
        Err(_) => ExifMeta::default(),
    }
}

fn from_exif(exif: &exif::Exif) -> ExifMeta {
    let orientation = exif
        .get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .map_or(orient::ORIENTATION_NORMAL, orient::sanitize);

    let has_exif = [Tag::Make, Tag::Model, Tag::DateTimeOriginal]
        .iter()
        .any(|tag| exif.get_field(*tag, In::PRIMARY).is_some());

    ExifMeta {
        orientation,
        has_exif,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dupdit_testkit::exif::inject_exif_app1;
    use dupdit_testkit::synth::{encode_jpeg_bytes, generate_photo};

    fn jpeg_with(orientation: Option<u16>, make: Option<&str>, dt: Option<&str>) -> Vec<u8> {
        let base = encode_jpeg_bytes(&generate_photo(64, 48, 1), 90);
        inject_exif_app1(&base, orientation, make, dt)
    }

    fn meta_of(bytes: &[u8]) -> ExifMeta {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.jpg");
        std::fs::write(&path, bytes).unwrap();
        read_container(&path)
    }

    #[test]
    fn reads_orientation_and_make() {
        let meta = meta_of(&jpeg_with(Some(6), Some("TestCam"), None));
        assert_eq!(meta.orientation, 6);
        assert!(meta.has_exif);
    }

    #[test]
    fn date_time_original_in_sub_ifd_counts_as_exif() {
        let meta = meta_of(&jpeg_with(None, None, Some("2025:01:02 03:04:05")));
        assert!(meta.has_exif);
        assert_eq!(meta.orientation, 1);
    }

    #[test]
    fn orientation_alone_does_not_count_as_camera_exif() {
        let meta = meta_of(&jpeg_with(Some(3), None, None));
        assert_eq!(meta.orientation, 3);
        assert!(!meta.has_exif);
    }

    #[test]
    fn plain_jpeg_and_garbage_have_default_meta() {
        let plain = encode_jpeg_bytes(&generate_photo(64, 48, 2), 90);
        assert_eq!(meta_of(&plain), ExifMeta::default());
        assert_eq!(meta_of(b"not an image at all"), ExifMeta::default());
        assert_eq!(
            read_container(Path::new("/definitely/not/here.jpg")),
            ExifMeta::default()
        );
    }
}
