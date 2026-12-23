use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{ColorType, GrayImage, ImageBuffer, Luma, Rgb, RgbImage, Rgba, RgbaImage};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use tiff::encoder::{TiffEncoder, colortype::Gray16};

/// Generates a deterministic, structured "photo-like" RGB image.
///
/// Uses smooth gradients plus layered geometric shapes and subtle texture so
/// perceptual hashes behave realistically (unlike pure white noise).
pub fn generate_photo(width: u32, height: u32, seed: u64) -> RgbImage {
    let mut rng = StdRng::seed_from_u64(seed);
    let r_base: f32 = rng.random_range(20.0..120.0);
    let g_base: f32 = rng.random_range(40.0..150.0);
    let b_base: f32 = rng.random_range(60.0..180.0);
    let freq_x: f32 = rng.random_range(2.0..6.0);
    let freq_y: f32 = rng.random_range(2.0..6.0);

    let shape_count = 14usize;
    let mut shapes = Vec::with_capacity(shape_count);
    for _ in 0..shape_count {
        let cx: f32 = rng.random_range(0.08..0.92);
        let cy: f32 = rng.random_range(0.08..0.92);
        let rx: f32 = rng.random_range(0.05..0.24);
        let ry: f32 = rng.random_range(0.05..0.24);
        let is_circle: bool = rng.random_bool(0.5);
        let color = [
            rng.random_range(0u8..=255),
            rng.random_range(0u8..=255),
            rng.random_range(0u8..=255),
        ];
        shapes.push((cx, cy, rx, ry, is_circle, color));
    }

    let mut img = RgbImage::new(width, height);
    let fw = width.max(1) as f32;
    let fh = height.max(1) as f32;

    for (x, y, px) in img.enumerate_pixels_mut() {
        let u = x as f32 / fw;
        let v = y as f32 / fh;

        let wave = ((u * freq_x * std::f32::consts::PI).sin()
            * (v * freq_y * std::f32::consts::PI).cos()
            * 0.5
            + 0.5)
            * 90.0;
        let mut r = (r_base + u * 110.0 + wave).clamp(0.0, 255.0);
        let mut g = (g_base + v * 90.0 + wave * 0.5).clamp(0.0, 255.0);
        let mut b = (b_base + (1.0 - u) * 80.0 - v * 40.0).clamp(0.0, 255.0);

        for &(cx, cy, rx, ry, is_circle, color) in &shapes {
            let dx = (u - cx) / rx;
            let dy = (v - cy) / ry;
            let inside = if is_circle {
                dx * dx + dy * dy <= 1.0
            } else {
                dx.abs() <= 1.0 && dy.abs() <= 1.0
            };
            if inside {
                r = r * 0.25 + f32::from(color[0]) * 0.75;
                g = g * 0.25 + f32::from(color[1]) * 0.75;
                b = b * 0.25 + f32::from(color[2]) * 0.75;
            }
        }

        *px = Rgb([r as u8, g as u8, b as u8]);
    }

    img
}

/// Generates a sparse-line white-background engineering drawing with a shared
/// border and title block in the bottom-right corner.
///
/// Different `seed` values produce distinctly different interior geometry while
/// keeping the exact same white background, outer border, and title block.
pub fn generate_drawing(
    width: u32,
    height: u32,
    seed: u64,
    tiny_revision_mark: Option<u32>,
) -> RgbImage {
    let mut img = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
    let stroke = (width.min(height) / 300).clamp(2, 6);
    let black = Rgb([20, 20, 20]);

    // Outer frame shared by all drawings.
    let margin = (width.min(height) / 30).max(8);
    draw_rect_outline(
        &mut img,
        margin,
        margin,
        width - margin,
        height - margin,
        stroke,
        black,
    );

    // Shared title block in the bottom-right corner.
    let tb_w = width / 4;
    let tb_h = height / 8;
    let tb_x0 = width - margin - tb_w;
    let tb_y0 = height - margin - tb_h;
    draw_rect_outline(
        &mut img,
        tb_x0,
        tb_y0,
        width - margin,
        height - margin,
        stroke,
        black,
    );
    draw_hline(
        &mut img,
        tb_x0,
        width - margin,
        tb_y0 + tb_h / 2,
        stroke / 2 + 1,
        black,
    );
    draw_vline(
        &mut img,
        tb_x0 + tb_w / 2,
        tb_y0,
        height - margin,
        stroke / 2 + 1,
        black,
    );

    // Unique interior CAD-like lines/boxes determined by `seed`.
    let mut rng = StdRng::seed_from_u64(seed);
    let x_min = margin * 2;
    let x_max = width.saturating_sub(margin * 2);
    let y_min = margin * 2;
    let y_max = tb_y0.saturating_sub(margin);

    let line_count = 16usize;
    for _ in 0..line_count {
        let horizontal = rng.random_bool(0.5);
        if horizontal {
            let x0 = rng.random_range(x_min..x_max.saturating_sub(40).max(x_min + 1));
            let x1 = rng.random_range(x0..x_max.max(x0 + 1));
            let y = rng.random_range(y_min..y_max.max(y_min + 1));
            draw_hline(&mut img, x0, x1, y, stroke, black);
        } else {
            let y0 = rng.random_range(y_min..y_max.saturating_sub(40).max(y_min + 1));
            let y1 = rng.random_range(y0..y_max.max(y0 + 1));
            let x = rng.random_range(x_min..x_max.max(x_min + 1));
            draw_vline(&mut img, x, y0, y1, stroke, black);
        }
    }

    // Add 3 bold interior rectangles so drawings differ meaningfully inside the frame.
    for _ in 0..3 {
        let bw = rng.random_range((width / 12).max(16)..(width / 4).max(32));
        let bh = rng.random_range((height / 12).max(16)..(height / 4).max(32));
        let x0 = rng.random_range(x_min..x_max.saturating_sub(bw).max(x_min + 1));
        let y0 = rng.random_range(y_min..y_max.saturating_sub(bh).max(y_min + 1));
        draw_rect_outline(&mut img, x0, y0, x0 + bw, y0 + bh, stroke * 2, black);
    }

    // Optional tiny revision mark inside the title block for informational SPEC case.
    if let Some(rev) = tiny_revision_mark {
        let mark_x = tb_x0 + 10 + (rev % 10) * 6;
        let mark_y = tb_y0 + 10;
        draw_rect_filled(
            &mut img,
            mark_x,
            mark_y,
            mark_x + 4,
            mark_y + 8,
            Rgb([0, 0, 0]),
        );
    }

    img
}

/// Generates a structured 16-bit grayscale image with values spanning the full `0..=65535` range.
pub fn generate_gray16(width: u32, height: u32, seed: u64) -> ImageBuffer<Luma<u16>, Vec<u16>> {
    let rgb = generate_photo(width, height, seed);
    let mut out = ImageBuffer::new(width, height);
    for (x, y, px) in out.enumerate_pixels_mut() {
        let p = rgb.get_pixel(x, y);
        let luma8 = (u16::from(p[0]) * 77 + u16::from(p[1]) * 150 + u16::from(p[2]) * 29) >> 8;
        // Spread across 16 bits with non-trivial lower byte.
        let luma16 = (luma8 << 8) | ((luma8.wrapping_mul(37)) & 0xFF);
        *px = Luma([luma16]);
    }
    out
}

/// Generates an RGBA image with a transparent border/region to test white-background compositing.
pub fn generate_rgba_with_alpha(width: u32, height: u32, seed: u64) -> RgbaImage {
    let rgb = generate_photo(width, height, seed);
    let mut out = RgbaImage::new(width, height);
    for (x, y, px) in out.enumerate_pixels_mut() {
        let p = rgb.get_pixel(x, y);
        let alpha = if x < width / 8 || y < height / 8 {
            0
        } else {
            255
        };
        *px = Rgba([p[0], p[1], p[2], alpha]);
    }
    out
}

/// Resizes an RGB image using high-quality triangle/catmull-rom filtering.
pub fn resize_rgb(img: &RgbImage, new_w: u32, new_h: u32) -> RgbImage {
    imageops::resize(img, new_w, new_h, FilterType::Triangle)
}

/// Resizes a 16-bit grayscale image.
pub fn resize_gray16(
    img: &ImageBuffer<Luma<u16>, Vec<u16>>,
    new_w: u32,
    new_h: u32,
) -> ImageBuffer<Luma<u16>, Vec<u16>> {
    imageops::resize(img, new_w, new_h, FilterType::Triangle)
}

/// Rotates an RGB image 90 degrees clockwise.
pub fn rotate90_cw(img: &RgbImage) -> RgbImage {
    imageops::rotate90(img)
}

/// Rotates an RGB image 90 degrees counter-clockwise.
pub fn rotate90_ccw(img: &RgbImage) -> RgbImage {
    imageops::rotate270(img)
}

/// Encodes an RGB image to JPEG bytes at the specified quality (1..=100).
pub fn encode_jpeg_bytes(img: &RgbImage, quality: u8) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality);
    encoder
        .encode(
            img.as_raw(),
            img.width(),
            img.height(),
            ColorType::Rgb8.into(),
        )
        .expect("JPEG encoding failed");
    buf
}

/// Writes an RGB image as a JPEG file.
pub fn save_jpeg(path: &Path, img: &RgbImage, quality: u8) {
    let bytes = encode_jpeg_bytes(img, quality);
    std::fs::write(path, bytes).expect("failed to write JPEG file");
}

/// Writes an RGB image as a PNG file.
pub fn save_png(path: &Path, img: &RgbImage) {
    img.save_with_format(path, image::ImageFormat::Png)
        .expect("failed to write PNG file");
}

/// Writes an RGBA image as a PNG file.
pub fn save_rgba_png(path: &Path, img: &RgbaImage) {
    img.save_with_format(path, image::ImageFormat::Png)
        .expect("failed to write RGBA PNG file");
}

/// Writes an RGB image as a WebP file (lossless via `image` crate).
pub fn save_webp(path: &Path, img: &RgbImage) {
    img.save_with_format(path, image::ImageFormat::WebP)
        .expect("failed to write WebP file");
}

/// Writes an RGB image as a BMP file.
pub fn save_bmp(path: &Path, img: &RgbImage) {
    img.save_with_format(path, image::ImageFormat::Bmp)
        .expect("failed to write BMP file");
}

/// Writes a 16-bit grayscale TIFF file.
pub fn save_tiff_gray16(path: &Path, img: &ImageBuffer<Luma<u16>, Vec<u16>>) {
    let file = File::create(path).expect("failed to create TIFF file");
    let writer = BufWriter::new(file);
    let mut encoder = TiffEncoder::new(writer).expect("failed to init TIFF encoder");
    encoder
        .write_image::<Gray16>(img.width(), img.height(), img.as_raw())
        .expect("failed to encode TIFF gray16");
}

/// Writes a very large sparse grayscale PNG (e.g. 11800×11800 ≈ 139MP) row by row
/// without allocating the full uncompressed image in memory.
pub fn save_huge_sparse_png(path: &Path, width: u32, height: u32) -> std::io::Result<()> {
    let file = File::create(path)?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder.write_header()?;
    let mut stream = png_writer.stream_writer()?;

    let mut white_row = vec![255u8; width as usize];
    let border_row = vec![20u8; width as usize];

    for y in 0..height {
        if y < 8 || y >= height - 8 || (y == height / 2) {
            stream.write_all(&border_row)?;
        } else {
            // Reset left/right border and a vertical divider.
            white_row[..8].fill(20);
            white_row[width as usize - 8..].fill(20);
            let mid = width as usize / 2;
            white_row[mid.saturating_sub(2)..(mid + 2).min(width as usize)].fill(20);
            stream.write_all(&white_row)?;
        }
    }

    stream.finish()?;
    Ok(())
}

/// Converts an RGB image to 8-bit grayscale using Rec.601 weights.
pub fn rgb_to_gray8(img: &RgbImage) -> GrayImage {
    let mut out = GrayImage::new(img.width(), img.height());
    for (x, y, px) in out.enumerate_pixels_mut() {
        let p = img.get_pixel(x, y);
        let v = (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]))
            .round()
            .clamp(0.0, 255.0) as u8;
        *px = Luma([v]);
    }
    out
}

fn draw_rect_filled(img: &mut RgbImage, x0: u32, y0: u32, x1: u32, y1: u32, color: Rgb<u8>) {
    let max_x = x1.min(img.width());
    let max_y = y1.min(img.height());
    for y in y0.min(max_y)..max_y {
        for x in x0.min(max_x)..max_x {
            img.put_pixel(x, y, color);
        }
    }
}

fn draw_hline(img: &mut RgbImage, x0: u32, x1: u32, y: u32, thickness: u32, color: Rgb<u8>) {
    draw_rect_filled(img, x0, y, x1, y.saturating_add(thickness), color);
}

fn draw_vline(img: &mut RgbImage, x: u32, y0: u32, y1: u32, thickness: u32, color: Rgb<u8>) {
    draw_rect_filled(img, x, y0, x.saturating_add(thickness), y1, color);
}

fn draw_rect_outline(
    img: &mut RgbImage,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    thickness: u32,
    color: Rgb<u8>,
) {
    draw_hline(img, x0, x1, y0, thickness, color);
    draw_hline(img, x0, x1, y1.saturating_sub(thickness), thickness, color);
    draw_vline(img, x0, y0, y1, thickness, color);
    draw_vline(img, x1.saturating_sub(thickness), y0, y1, thickness, color);
}
