//! End-to-end decoding of every supported container against independently
//! computed references (M1c). Fixtures come from `dupdit-testkit`.

use std::fs;
use std::path::Path;

use dupdit_core::decode::{
    AreaResizer, DecodeError, Decoded, GRAY_PIXELS, GRAY_SIDE, MemoryBudget, decode_file, orient,
};
use dupdit_testkit::exif::{build_exif_tiff, inject_exif_app1};
use dupdit_testkit::rawfile::{
    GrayTiffSpec, TiffLayout, build_gray_tiff, build_interlaced_gray_png,
};
use dupdit_testkit::synth::{
    encode_jpeg_bytes, generate_gray16, generate_photo, generate_rgba_with_alpha, rgb_to_gray8,
    save_bmp, save_png, save_rgba_png, save_tiff_gray16, save_webp,
};
use image::{RgbImage, imageops};
use tempfile::TempDir;

fn budget() -> MemoryBudget {
    MemoryBudget::new(256 * 1024 * 1024)
}

fn decode(path: &Path) -> Decoded {
    decode_file(path, &budget()).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Area-averages gray rows produced by `row(y, buffer)` down to 256×256.
fn reference(width: u32, height: u32, mut row: impl FnMut(u32, &mut [u8])) -> Vec<u8> {
    let mut resizer = AreaResizer::new(width, height).unwrap();
    let mut buffer = vec![0u8; width as usize];
    for y in 0..height {
        row(y, &mut buffer);
        resizer.push_row(&buffer).unwrap();
    }
    resizer.finish().unwrap().to_vec()
}

fn reference_rgb(img: &RgbImage) -> Vec<u8> {
    let gray = rgb_to_gray8(img);
    reference(img.width(), img.height(), |y, out| {
        for (x, px) in out.iter_mut().enumerate() {
            *px = gray.get_pixel(x as u32, y).0[0];
        }
    })
}

fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap()
}

fn mean_diff(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    total as f64 / a.len() as f64
}

fn tmp() -> TempDir {
    TempDir::new().unwrap()
}

// ---------------------------------------------------------------- PNG

#[test]
fn png_rgb_matches_reference() {
    let dir = tmp();
    let photo = generate_photo(300, 200, 7);
    let path = dir.path().join("photo.png");
    save_png(&path, &photo);

    let d = decode(&path);
    assert_eq!(
        (d.width, d.height, d.orientation, d.has_exif),
        (300, 200, 1, false)
    );
    assert!(max_diff(&d.gray256[..], &reference_rgb(&photo)) <= 1);
}

#[test]
fn png_alpha_is_composited_over_white() {
    let dir = tmp();
    let rgba = generate_rgba_with_alpha(256, 192, 3);
    let path = dir.path().join("alpha.png");
    save_rgba_png(&path, &rgba);

    let mut flat = RgbImage::new(rgba.width(), rgba.height());
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = f32::from(px[3]) / 255.0;
        let blend = |c: u8| (f32::from(c) * a + 255.0 * (1.0 - a)).round() as u8;
        flat.put_pixel(x, y, image::Rgb([blend(px[0]), blend(px[1]), blend(px[2])]));
    }

    let d = decode(&path);
    assert!(max_diff(&d.gray256[..], &reference_rgb(&flat)) <= 2);
}

fn write_png(
    path: &Path,
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    configure: impl FnOnce(&mut png::Encoder<'_, fs::File>),
    data: &[u8],
) {
    let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), width, height);
    encoder.set_color(color);
    encoder.set_depth(depth);
    configure(&mut encoder);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
}

#[test]
fn png_16bit_keeps_the_high_byte() {
    let dir = tmp();
    let path = dir.path().join("deep.png");
    let mut data = Vec::new();
    for y in 0..256u32 {
        for x in 0..256u32 {
            let high = ((x + y) % 256) as u16;
            data.extend_from_slice(&((high << 8) | 0x4D).to_be_bytes());
        }
    }
    write_png(
        &path,
        256,
        256,
        png::ColorType::Grayscale,
        png::BitDepth::Sixteen,
        |_| {},
        &data,
    );

    let d = decode(&path);
    for y in 0..GRAY_SIDE {
        for x in 0..GRAY_SIDE {
            assert_eq!(d.gray256[y * GRAY_SIDE + x], ((x + y) % 256) as u8);
        }
    }
}

#[test]
fn png_one_bit_and_palette_expand_to_the_full_range() {
    let dir = tmp();
    let cell = |x: usize, y: usize| ((x / 8 + y / 8) % 2) as u8;

    let mut packed = Vec::new();
    let mut indices = Vec::new();
    for y in 0..256usize {
        for byte in 0..32usize {
            let mut b = 0u8;
            for bit in 0..8usize {
                b |= cell(byte * 8 + bit, y) << (7 - bit);
            }
            packed.push(b);
        }
        indices.extend((0..256usize).map(|x| cell(x, y)));
    }

    let one_bit = dir.path().join("one_bit.png");
    write_png(
        &one_bit,
        256,
        256,
        png::ColorType::Grayscale,
        png::BitDepth::One,
        |_| {},
        &packed,
    );
    let palette = dir.path().join("palette.png");
    write_png(
        &palette,
        256,
        256,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        |e| e.set_palette(vec![0, 0, 0, 255, 255, 255]),
        &indices,
    );

    for path in [one_bit, palette] {
        let d = decode(&path);
        for y in 0..GRAY_SIDE {
            for x in 0..GRAY_SIDE {
                assert_eq!(
                    d.gray256[y * GRAY_SIDE + x],
                    cell(x, y) * 255,
                    "{} at ({x},{y})",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn png_interlaced_matches_progressive() {
    let dir = tmp();
    let (w, h) = (301u32, 187u32);
    let pixel = |x: u32, y: u32| ((x * 5 + y * 3) % 256) as u8;

    let interlaced = dir.path().join("adam7.png");
    fs::write(&interlaced, build_interlaced_gray_png(w, h, pixel)).unwrap();

    let progressive = dir.path().join("plain.png");
    let data: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| pixel(x, y)))
        .collect();
    write_png(
        &progressive,
        w,
        h,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        |_| {},
        &data,
    );

    let a = decode(&interlaced);
    let b = decode(&progressive);
    assert_eq!((a.width, a.height), (w, h));
    assert_eq!(a.gray256[..], b.gray256[..]);
}

#[test]
fn png_exif_chunk_orientation_is_applied() {
    let dir = tmp();
    let (w, h) = (200u32, 120u32);
    let data: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| ((x * 3 + y * 7) % 256) as u8))
        .collect();

    let plain = dir.path().join("plain.png");
    write_png(
        &plain,
        w,
        h,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        |_| {},
        &data,
    );

    let tagged = dir.path().join("tagged.png");
    let mut encoder = png::Encoder::new(fs::File::create(&tagged).unwrap(), w, h);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_chunk(
            png::chunk::eXIf,
            &build_exif_tiff(Some(6), Some("TestCam"), None),
        )
        .unwrap();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();

    let base = decode(&plain);
    let d = decode(&tagged);
    assert_eq!(
        (d.width, d.height, d.orientation, d.has_exif),
        (h, w, 6, true)
    );
    assert_eq!(d.gray256[..], orient::apply(6, &base.gray256)[..]);
}

// --------------------------------------------------------------- TIFF

#[test]
fn tiff_gray16_uses_the_high_byte() {
    let dir = tmp();
    let img = generate_gray16(220, 130, 9);
    let path = dir.path().join("deep.tif");
    save_tiff_gray16(&path, &img);

    let expected = reference(220, 130, |y, out| {
        for (x, px) in out.iter_mut().enumerate() {
            *px = (img.get_pixel(x as u32, y).0[0] >> 8) as u8;
        }
    });
    let d = decode(&path);
    assert_eq!((d.width, d.height), (220, 130));
    assert_eq!(d.gray256[..], expected[..]);
}

fn tiff_image(spec: &GrayTiffSpec, pixel: impl Fn(u32, u32) -> u8 + Copy) -> Vec<u8> {
    let (w, h) = (spec.width, spec.height);
    reference(w, h, |y, out| {
        for (x, px) in out.iter_mut().enumerate() {
            *px = pixel(x as u32, y);
        }
    })
}

#[test]
fn tiff_strips_tiles_and_single_strip_agree() {
    let dir = tmp();
    let (w, h) = (50u32, 37u32);
    let pixel = |x: u32, y: u32| ((x * 11 + y * 5) % 256) as u8;

    let layouts = [
        ("strips", TiffLayout::Strips { rows_per_strip: 7 }),
        ("one_strip", TiffLayout::Strips { rows_per_strip: h }),
        (
            "tiles",
            TiffLayout::Tiles {
                tile_w: 16,
                tile_h: 16,
            },
        ),
        (
            "tiles_wide",
            TiffLayout::Tiles {
                tile_w: 64,
                tile_h: 16,
            },
        ),
    ];
    let expected = tiff_image(&GrayTiffSpec::new(w, h, 8, layouts[0].1), pixel);
    for (name, layout) in layouts {
        let spec = GrayTiffSpec::new(w, h, 8, layout);
        let path = dir.path().join(format!("{name}.tif"));
        fs::write(&path, build_gray_tiff(&spec, pixel)).unwrap();
        let d = decode(&path);
        assert_eq!((d.width, d.height), (w, h), "{name}");
        assert_eq!(d.gray256[..], expected[..], "{name}");
    }
}

#[test]
fn tiff_one_bit_respects_photometric_interpretation() {
    let dir = tmp();
    let (w, h) = (45u32, 30u32);
    let bit = |x: u32, y: u32| u8::from((x / 3 + y / 2).is_multiple_of(2));

    for white_is_zero in [false, true] {
        for layout in [
            TiffLayout::Strips { rows_per_strip: 8 },
            TiffLayout::Tiles {
                tile_w: 16,
                tile_h: 16,
            },
        ] {
            let mut spec = GrayTiffSpec::new(w, h, 1, layout);
            spec.white_is_zero = white_is_zero;
            let layout_name = match layout {
                TiffLayout::Strips { .. } => "strips",
                TiffLayout::Tiles { .. } => "tiles",
            };
            let path = dir
                .path()
                .join(format!("bits_{white_is_zero}_{layout_name}.tif"));
            fs::write(&path, build_gray_tiff(&spec, bit)).unwrap();

            // BlackIsZero: sample 1 is white. WhiteIsZero: sample 1 is black.
            let gray = |x: u32, y: u32| {
                let white = (bit(x, y) == 1) != white_is_zero;
                if white { 255 } else { 0 }
            };
            let expected = tiff_image(&spec, gray);
            let d = decode(&path);
            assert_eq!(
                d.gray256[..],
                expected[..],
                "white_is_zero={white_is_zero} {layout:?}"
            );
        }
    }
}

#[test]
fn tiff_metadata_comes_from_the_tiff_tags() {
    let dir = tmp();
    let layout = TiffLayout::Strips { rows_per_strip: 10 };
    let pixel = |x: u32, y: u32| ((x + y) % 256) as u8;
    let make = |name: &str, tweak: &dyn Fn(&mut GrayTiffSpec)| {
        let mut spec = GrayTiffSpec::new(40, 20, 8, layout);
        tweak(&mut spec);
        let path = dir.path().join(name);
        fs::write(&path, build_gray_tiff(&spec, pixel)).unwrap();
        decode(&path)
    };

    let plain = make("plain.tif", &|_| {});
    assert_eq!((plain.orientation, plain.has_exif), (1, false));

    let rotated = make("rotated.tif", &|s| s.orientation = Some(8));
    assert_eq!((rotated.orientation, rotated.has_exif), (8, false));
    assert_eq!((rotated.width, rotated.height), (20, 40));
    assert_eq!(rotated.gray256[..], orient::apply(8, &plain.gray256)[..]);

    let camera = make("camera.tif", &|s| s.make = Some("TestCam"));
    assert!(camera.has_exif);

    let dated = make("dated.tif", &|s| {
        s.date_time_original = Some("2025:01:02 03:04:05")
    });
    assert!(dated.has_exif, "DateTimeOriginal lives in the Exif sub-IFD");
    assert_eq!(
        dated.gray256[..],
        plain.gray256[..],
        "sub-IFD read must not disturb pixels"
    );
}

// ------------------------------------------------ JPEG / WebP / BMP

#[test]
fn webp_and_bmp_are_lossless_matches() {
    let dir = tmp();
    let photo = generate_photo(260, 180, 21);
    let expected = reference_rgb(&photo);

    let webp = dir.path().join("p.webp");
    save_webp(&webp, &photo);
    let bmp = dir.path().join("p.bmp");
    save_bmp(&bmp, &photo);

    for path in [webp, bmp] {
        let d = decode(&path);
        assert_eq!((d.width, d.height), (260, 180), "{}", path.display());
        assert!(
            max_diff(&d.gray256[..], &expected) <= 1,
            "{}",
            path.display()
        );
    }
}

#[test]
#[test]
fn jpeg_large_image_uses_reduced_idct_and_keeps_original_dimensions() {
    let dir = tmp();
    let photo = RgbImage::from_pixel(2048, 1536, image::Rgb([120, 80, 200]));
    let path = dir.path().join("large.jpg");
    fs::write(&path, encode_jpeg_bytes(&photo, 95)).unwrap();

    let d = decode(&path);
    assert_eq!((d.width, d.height), (2048, 1536));
    assert!(d.gray256.iter().all(|pixel| pixel.abs_diff(106) <= 2));
}

fn jpeg_is_close_to_the_lossless_reference() {
    let dir = tmp();
    let photo = generate_photo(320, 240, 33);
    let path = dir.path().join("p.jpg");
    fs::write(&path, encode_jpeg_bytes(&photo, 92)).unwrap();

    let d = decode(&path);
    assert_eq!(
        (d.width, d.height, d.orientation, d.has_exif),
        (320, 240, 1, false)
    );
    assert!(mean_diff(&d.gray256[..], &reference_rgb(&photo)) < 2.0);
}

/// The photo as a viewer shows it after applying EXIF `orientation`.
fn displayed(photo: &RgbImage, orientation: u8) -> RgbImage {
    match orientation {
        2 => imageops::flip_horizontal(photo),
        3 => imageops::rotate180(photo),
        4 => imageops::flip_vertical(photo),
        5 => imageops::flip_horizontal(&imageops::rotate90(photo)),
        6 => imageops::rotate90(photo),
        7 => imageops::flip_vertical(&imageops::rotate90(photo)),
        8 => imageops::rotate270(photo),
        _ => photo.clone(),
    }
}

#[test]
fn jpeg_exif_orientation_matches_the_displayed_image() {
    let dir = tmp();
    let photo = generate_photo(320, 200, 44);
    let jpeg = encode_jpeg_bytes(&photo, 92);

    for orientation in 1..=8u8 {
        let path = dir.path().join(format!("o{orientation}.jpg"));
        fs::write(
            &path,
            inject_exif_app1(&jpeg, Some(u16::from(orientation)), Some("TestCam"), None),
        )
        .unwrap();

        let d = decode(&path);
        let shown = displayed(&photo, orientation);
        assert_eq!(
            (d.width, d.height),
            (shown.width(), shown.height()),
            "o={orientation}"
        );
        assert_eq!(d.orientation, orientation);
        assert!(d.has_exif);
        let diff = mean_diff(&d.gray256[..], &reference_rgb(&shown));
        assert!(diff < 3.0, "orientation {orientation}: mean diff {diff}");
    }
}

#[test]
fn jpeg_has_exif_follows_make_model_and_date() {
    let dir = tmp();
    let jpeg = encode_jpeg_bytes(&generate_photo(120, 90, 55), 90);
    let check = |name: &str, bytes: Vec<u8>| {
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        decode(&path).has_exif
    };

    assert!(!check("none.jpg", jpeg.clone()));
    assert!(!check(
        "orient_only.jpg",
        inject_exif_app1(&jpeg, Some(3), None, None)
    ));
    assert!(check(
        "make.jpg",
        inject_exif_app1(&jpeg, None, Some("Cam"), None)
    ));
    assert!(check(
        "date.jpg",
        inject_exif_app1(&jpeg, None, None, Some("2025:05:06 07:08:09"))
    ));
}

// ------------------------------------------------------ error cases

#[test]
fn format_is_detected_from_content_not_extension() {
    let dir = tmp();
    let photo = generate_photo(100, 80, 66);
    let real_png = dir.path().join("real.png");
    save_png(&real_png, &photo);
    let disguised = dir.path().join("looks_like.jpg");
    fs::copy(&real_png, &disguised).unwrap();

    assert_eq!(
        decode(&real_png).gray256[..],
        decode(&disguised).gray256[..]
    );
}

#[test]
fn unusable_files_report_a_reason_instead_of_panicking() {
    let dir = tmp();
    let write = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        path
    };
    let budget = budget();

    for (name, bytes) in [
        ("empty.jpg", &b""[..]),
        ("text.png", &b"this is not an image"[..]),
        ("avif.avif", &b"\0\0\0\x1cftypavif\0\0\0\0avifmif1"[..]),
    ] {
        let err = decode_file(&write(name, bytes), &budget).unwrap_err();
        assert!(matches!(err, DecodeError::Unsupported(_)), "{name}: {err}");
    }

    let photo = generate_photo(64, 64, 1);
    let good = dir.path().join("good.png");
    save_png(&good, &photo);
    let full = fs::read(&good).unwrap();
    let truncated = write("truncated.png", &full[..full.len() / 2]);
    assert!(decode_file(&truncated, &budget).is_err());

    // The JPEG decoder is lenient: a truncated file may decode with a blank
    // tail instead of failing. Either outcome is acceptable here; what matters
    // is that it neither panics nor leaks budget.
    let jpeg = encode_jpeg_bytes(&photo, 90);
    let cut_jpeg = write("cut.jpg", &jpeg[..jpeg.len() / 3]);
    let _ = decode_file(&cut_jpeg, &budget);
    assert_eq!(budget.used_bytes(), 0);

    let missing = dir.path().join("missing.png");
    assert!(matches!(
        decode_file(&missing, &budget),
        Err(DecodeError::Io(_))
    ));
}

#[test]
fn memory_is_released_after_success_and_after_failure() {
    let dir = tmp();
    let budget = MemoryBudget::new(64 * 1024 * 1024);

    let ok = dir.path().join("ok.jpg");
    fs::write(&ok, encode_jpeg_bytes(&generate_photo(200, 150, 5), 90)).unwrap();
    decode_file(&ok, &budget).unwrap();
    assert_eq!(budget.used_bytes(), 0);

    let bad = dir.path().join("bad.png");
    let png_head = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
    fs::write(&bad, png_head).unwrap();
    assert!(decode_file(&bad, &budget).is_err());
    assert_eq!(budget.used_bytes(), 0);
}

#[test]
fn gray_matrix_has_the_documented_size() {
    assert_eq!(GRAY_PIXELS, 65_536);
    let dir = tmp();
    let path = dir.path().join("tiny.png");
    save_png(&path, &generate_photo(1, 1, 0));
    assert_eq!(decode(&path).gray256.len(), GRAY_PIXELS);
}
