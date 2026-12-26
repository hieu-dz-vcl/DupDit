//! Minimal ICC profile builders and wide-gamut helpers for color-management fixtures.
//!
//! Only matrix/TRC RGB profiles are produced (ICC v2.4, `curv` tables), which is
//! enough to exercise "tagged Display P3 vs sRGB" paths without shipping binary
//! profile files in the repository.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use image::{Rgb, RgbImage};

/// D50 PCS white point used by ICC profiles.
const D50: [f64; 3] = [0.9642, 1.0, 0.8249];

/// sRGB colorants adapted to D50 (Bradford).
const SRGB_D50: [[f64; 3]; 3] = [
    [0.4360, 0.2225, 0.0139],
    [0.3851, 0.7169, 0.0971],
    [0.1431, 0.0606, 0.7141],
];

/// Display P3 colorants adapted to D50 (Bradford).
const P3_D50: [[f64; 3]; 3] = [
    [0.5151, 0.2412, -0.0011],
    [0.2920, 0.6922, 0.0419],
    [0.1571, 0.0666, 0.7841],
];

/// Builds a Display P3 matrix/TRC profile (sRGB transfer curve).
pub fn display_p3_profile() -> Vec<u8> {
    build_profile("DupDit test Display P3", P3_D50)
}

/// Builds an sRGB matrix/TRC profile.
pub fn srgb_profile() -> Vec<u8> {
    build_profile("DupDit test sRGB", SRGB_D50)
}

fn s15f16(value: f64) -> [u8; 4] {
    ((value * 65536.0).round() as i32).to_be_bytes()
}

fn xyz_tag(xyz: [f64; 3]) -> Vec<u8> {
    let mut out = b"XYZ \0\0\0\0".to_vec();
    for value in xyz {
        out.extend_from_slice(&s15f16(value));
    }
    out
}

fn text_tag(text: &str) -> Vec<u8> {
    let mut out = b"text\0\0\0\0".to_vec();
    out.extend_from_slice(text.as_bytes());
    out.push(0);
    out
}

fn desc_tag(text: &str) -> Vec<u8> {
    let mut out = b"desc\0\0\0\0".to_vec();
    out.extend_from_slice(&(text.len() as u32 + 1).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    out.push(0);
    out.extend_from_slice(&0u32.to_be_bytes()); // Unicode language code
    out.extend_from_slice(&0u32.to_be_bytes()); // Unicode count
    out.extend_from_slice(&0u16.to_be_bytes()); // ScriptCode code
    out.push(0); // ScriptCode count
    out.extend_from_slice(&[0u8; 67]);
    out
}

/// Encodes an sRGB-style transfer curve as a 1024-entry ICC `curv` table.
fn srgb_curve_tag() -> Vec<u8> {
    const ENTRIES: usize = 1024;
    let mut out = b"curv\0\0\0\0".to_vec();
    out.extend_from_slice(&(ENTRIES as u32).to_be_bytes());
    for i in 0..ENTRIES {
        let encoded = i as f64 / (ENTRIES - 1) as f64;
        let linear = srgb_to_linear(encoded);
        out.extend_from_slice(&((linear * 65535.0).round() as u16).to_be_bytes());
    }
    out
}

fn build_profile(description: &str, colorants: [[f64; 3]; 3]) -> Vec<u8> {
    let curve = srgb_curve_tag();
    let tags: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"desc", desc_tag(description)),
        (b"cprt", text_tag("Public domain test profile")),
        (b"wtpt", xyz_tag(D50)),
        (b"rXYZ", xyz_tag(colorants[0])),
        (b"gXYZ", xyz_tag(colorants[1])),
        (b"bXYZ", xyz_tag(colorants[2])),
    ];
    // The three TRC tags intentionally share one data block.
    let table_len = 4 + (tags.len() + 3) * 12;
    let mut cursor = 128 + table_len;
    let mut table = Vec::new();
    let mut data = Vec::new();
    table.extend_from_slice(&((tags.len() + 3) as u32).to_be_bytes());
    for (signature, payload) in &tags {
        table.extend_from_slice(*signature);
        table.extend_from_slice(&(cursor as u32).to_be_bytes());
        table.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        data.extend_from_slice(payload);
        let pad = (4 - payload.len() % 4) % 4;
        data.extend(std::iter::repeat_n(0u8, pad));
        cursor += payload.len() + pad;
    }
    for signature in [b"rTRC", b"gTRC", b"bTRC"] {
        table.extend_from_slice(signature);
        table.extend_from_slice(&(cursor as u32).to_be_bytes());
        table.extend_from_slice(&(curve.len() as u32).to_be_bytes());
    }
    data.extend_from_slice(&curve);

    let total = 128 + table.len() + data.len();
    let mut header = vec![0u8; 128];
    header[0..4].copy_from_slice(&(total as u32).to_be_bytes());
    header[8..12].copy_from_slice(&0x0240_0000u32.to_be_bytes()); // v2.4
    header[12..16].copy_from_slice(b"mntr");
    header[16..20].copy_from_slice(b"RGB ");
    header[20..24].copy_from_slice(b"XYZ ");
    header[24..26].copy_from_slice(&2026u16.to_be_bytes());
    header[26..28].copy_from_slice(&1u16.to_be_bytes());
    header[28..30].copy_from_slice(&1u16.to_be_bytes());
    header[36..40].copy_from_slice(b"acsp");
    for (slot, value) in D50.iter().enumerate() {
        header[68 + slot * 4..72 + slot * 4].copy_from_slice(&s15f16(*value));
    }

    let mut profile = header;
    profile.extend_from_slice(&table);
    profile.extend_from_slice(&data);
    profile
}

/// Inserts an ICC profile into a JPEG as APP2 `ICC_PROFILE` segments.
///
/// Profiles larger than one segment are split into numbered chunks.
pub fn inject_icc_app2(jpeg_bytes: &[u8], profile: &[u8]) -> Vec<u8> {
    assert!(
        jpeg_bytes.len() >= 2 && jpeg_bytes[0] == 0xFF && jpeg_bytes[1] == 0xD8,
        "input must be a JPEG starting with SOI marker"
    );
    const MAX_CHUNK: usize = 65_519;
    let chunks: Vec<&[u8]> = profile.chunks(MAX_CHUNK).collect();
    let mut out = Vec::with_capacity(jpeg_bytes.len() + profile.len() + 32 * chunks.len());
    out.extend_from_slice(&jpeg_bytes[..2]);
    for (index, chunk) in chunks.iter().enumerate() {
        let length = u16::try_from(chunk.len() + 2 + 14).expect("ICC chunk fits in a segment");
        out.extend_from_slice(&[0xFF, 0xE2]);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(b"ICC_PROFILE\0");
        out.push(index as u8 + 1);
        out.push(chunks.len() as u8);
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&jpeg_bytes[2..]);
    out
}

/// Writes an RGB PNG with an embedded ICC profile (`iCCP` chunk).
pub fn save_png_with_icc(path: &Path, img: &RgbImage, profile: &[u8]) {
    let mut info = png::Info::with_size(img.width(), img.height());
    info.color_type = png::ColorType::Rgb;
    info.bit_depth = png::BitDepth::Eight;
    info.icc_profile = Some(std::borrow::Cow::Owned(profile.to_vec()));
    let writer = BufWriter::new(File::create(path).expect("failed to create PNG file"));
    let encoder = png::Encoder::with_info(writer, info).expect("failed to start PNG encoder");
    let mut png_writer = encoder.write_header().expect("failed to write PNG header");
    png_writer
        .write_image_data(img.as_raw())
        .expect("failed to write PNG data");
}

fn srgb_to_linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

// Linear Display P3 <-> linear sRGB (both D65), via XYZ.
const P3_TO_SRGB: [[f64; 3]; 3] = [
    [1.224_940_2, -0.224_940_2, 0.0],
    [-0.042_056_95, 1.042_056_95, 0.0],
    [-0.019_637_55, -0.078_636_05, 1.098_273_6],
];
const SRGB_TO_P3: [[f64; 3]; 3] = [
    [0.822_461_97, 0.177_538_03, 0.0],
    [0.033_194_2, 0.966_805_8, 0.0],
    [0.017_082_63, 0.072_397_44, 0.910_519_9],
];

fn convert(img: &RgbImage, matrix: &[[f64; 3]; 3]) -> RgbImage {
    let mut out = RgbImage::new(img.width(), img.height());
    for (x, y, pixel) in img.enumerate_pixels() {
        let linear = [
            srgb_to_linear(f64::from(pixel[0]) / 255.0),
            srgb_to_linear(f64::from(pixel[1]) / 255.0),
            srgb_to_linear(f64::from(pixel[2]) / 255.0),
        ];
        let mut encoded = [0u8; 3];
        for (channel, row) in matrix.iter().enumerate() {
            let value = row[0] * linear[0] + row[1] * linear[1] + row[2] * linear[2];
            encoded[channel] = (linear_to_srgb(value) * 255.0).round() as u8;
        }
        out.put_pixel(x, y, Rgb(encoded));
    }
    out
}

/// Re-encodes pixel values that are sRGB-encoded into Display P3 numbers so the
/// result looks the same on a color-managed viewer when tagged as P3.
pub fn srgb_values_to_p3(img: &RgbImage) -> RgbImage {
    convert(img, &SRGB_TO_P3)
}

/// Inverse of [`srgb_values_to_p3`] (out-of-gamut colors are clipped).
pub fn p3_values_to_srgb(img: &RgbImage) -> RgbImage {
    convert(img, &P3_TO_SRGB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_have_valid_headers_and_sizes() {
        for profile in [display_p3_profile(), srgb_profile()] {
            let declared = u32::from_be_bytes(profile[0..4].try_into().unwrap()) as usize;
            assert_eq!(declared, profile.len());
            assert_eq!(&profile[36..40], b"acsp");
            assert_eq!(&profile[16..20], b"RGB ");
            let tag_count = u32::from_be_bytes(profile[128..132].try_into().unwrap());
            assert_eq!(tag_count, 9);
        }
    }

    #[test]
    fn p3_round_trip_stays_close_inside_srgb_gamut() {
        let mut img = RgbImage::new(4, 1);
        for (x, color) in [
            [10, 20, 30],
            [200, 100, 50],
            [128, 128, 128],
            [250, 250, 250],
        ]
        .into_iter()
        .enumerate()
        {
            img.put_pixel(x as u32, 0, Rgb(color));
        }
        let back = p3_values_to_srgb(&srgb_values_to_p3(&img));
        for (a, b) in img.pixels().zip(back.pixels()) {
            for channel in 0..3 {
                assert!(a[channel].abs_diff(b[channel]) <= 2, "{a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn neutral_gray_is_unchanged_by_gamut_conversion() {
        let img = RgbImage::from_pixel(1, 1, Rgb([128, 128, 128]));
        let converted = srgb_values_to_p3(&img);
        assert!(converted.get_pixel(0, 0)[0].abs_diff(128) <= 1);
    }

    #[test]
    fn jpeg_injection_keeps_soi_and_adds_app2() {
        let jpeg = crate::synth::encode_jpeg_bytes(&RgbImage::from_pixel(8, 8, Rgb([1, 2, 3])), 90);
        let tagged = inject_icc_app2(&jpeg, &display_p3_profile());
        assert_eq!(&tagged[..2], &[0xFF, 0xD8]);
        assert_eq!(&tagged[2..4], &[0xFF, 0xE2]);
        assert!(tagged.len() > jpeg.len());
    }
}
