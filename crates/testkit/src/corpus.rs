//! Labelled benchmark corpus generator for the matching harness.
//!
//! Produces image files plus `images.csv` / `pairs.csv` manifests that follow
//! `docs/benchmark/near_duplicate_search.md`. Everything is synthetic and
//! deterministic for a given [`CorpusSpec`]; no real user data is involved.
//!
//! Pair labels:
//! * `positive`      – same visual content, must be grouped automatically.
//! * `hard_negative` – looks alike but must **not** be auto-matched
//!   (a human-review "suspect" outcome is acceptable).
//! * `easy_negative` – unrelated images.
//! * `uncertain`     – ambiguous provenance; reported but excluded from scores.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage, imageops};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use sha2::{Digest, Sha256};

use crate::exif::inject_exif_app1;
use crate::icc::{
    display_p3_profile, inject_icc_app2, save_png_with_icc, srgb_profile, srgb_values_to_p3,
};
use crate::synth::{
    encode_jpeg_bytes, generate_photo, generate_sparse_graphic, resize_rgb, rgb_to_gray8,
    rotate90_ccw, save_bmp, save_jpeg, save_png, save_rgba_png, save_webp,
};

/// Ground-truth label of a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairLabel {
    Positive,
    HardNegative,
    EasyNegative,
    Uncertain,
}

impl PairLabel {
    pub fn as_str(self) -> &'static str {
        match self {
            PairLabel::Positive => "positive",
            PairLabel::HardNegative => "hard_negative",
            PairLabel::EasyNegative => "easy_negative",
            PairLabel::Uncertain => "uncertain",
        }
    }
}

/// Parameters of a generated corpus.
#[derive(Debug, Clone)]
pub struct CorpusSpec {
    /// Number of natural, photo-like base images.
    pub photo_bases: usize,
    /// Number of high-contrast sparse-background graphic base images.
    pub graphic_bases: usize,
    pub seed: u64,
}

impl Default for CorpusSpec {
    fn default() -> Self {
        Self {
            photo_bases: 12,
            graphic_bases: 12,
            seed: 7,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CorpusImage {
    pub image_id: String,
    pub relative_path: String,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub format: &'static str,
    pub source_project_id: String,
    pub source_image_id: String,
    pub variant_family: String,
    pub split: &'static str,
}

#[derive(Debug, Clone)]
pub struct CorpusPair {
    pub pair_id: String,
    pub left_image_id: String,
    pub right_image_id: String,
    pub label: PairLabel,
    pub case_family: String,
    pub split: &'static str,
    pub annotation_note: String,
}

/// In-memory description of a generated corpus.
#[derive(Debug, Clone, Default)]
pub struct Corpus {
    pub images: Vec<CorpusImage>,
    pub pairs: Vec<CorpusPair>,
}

impl Corpus {
    pub fn count(&self, label: PairLabel) -> usize {
        self.pairs.iter().filter(|pair| pair.label == label).count()
    }

    /// `images.csv` manifest text.
    pub fn images_csv(&self) -> String {
        let mut out = String::from(
            "image_id,relative_path,sha256,width,height,format,source_project_id,source_image_id,variant_family,split\n",
        );
        for image in &self.images {
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{},{},{},{}",
                image.image_id,
                image.relative_path,
                image.sha256,
                image.width,
                image.height,
                image.format,
                image.source_project_id,
                image.source_image_id,
                image.variant_family,
                image.split
            );
        }
        out
    }

    /// `pairs.csv` manifest text.
    pub fn pairs_csv(&self) -> String {
        let mut out = String::from(
            "pair_id,left_image_id,right_image_id,label,case_family,split,annotation_note\n",
        );
        for pair in &self.pairs {
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{}",
                pair.pair_id,
                pair.left_image_id,
                pair.right_image_id,
                pair.label.as_str(),
                pair.case_family,
                pair.split,
                pair.annotation_note
            );
        }
        out
    }
}

struct Builder {
    root: PathBuf,
    corpus: Corpus,
}

#[derive(Clone, Copy)]
enum Encoding {
    Png,
    Jpeg(u8),
    WebP,
    Bmp,
    Tiff,
}

impl Encoding {
    fn extension(self) -> &'static str {
        match self {
            Encoding::Png => "png",
            Encoding::Jpeg(_) => "jpg",
            Encoding::WebP => "webp",
            Encoding::Bmp => "bmp",
            Encoding::Tiff => "tif",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Encoding::Png => "png",
            Encoding::Jpeg(_) => "jpeg",
            Encoding::WebP => "webp",
            Encoding::Bmp => "bmp",
            Encoding::Tiff => "tiff",
        }
    }
}

/// Source-level metadata attached to every image of one base image.
#[derive(Clone)]
struct Source {
    index: usize,
    project: &'static str,
}

impl Builder {
    fn split_for(index: usize) -> &'static str {
        match index % 5 {
            0..=2 => "development",
            3 => "validation",
            _ => "test",
        }
    }

    fn register(
        &mut self,
        relative: &str,
        width: u32,
        height: u32,
        format: &'static str,
        source: &Source,
        family: &str,
    ) -> String {
        let bytes = fs::read(self.root.join(relative)).expect("generated image must exist");
        let sha256 = Sha256::digest(&bytes)
            .iter()
            .fold(String::new(), |mut acc, byte| {
                let _ = write!(acc, "{byte:02x}");
                acc
            });
        let image_id = format!("img_{:05}", self.corpus.images.len() + 1);
        self.corpus.images.push(CorpusImage {
            image_id: image_id.clone(),
            relative_path: relative.to_owned(),
            sha256,
            width,
            height,
            format,
            source_project_id: format!("proj_{}", source.project),
            source_image_id: format!("src_{:04}", source.index),
            variant_family: family.to_owned(),
            split: Self::split_for(source.index),
        });
        image_id
    }

    fn save(
        &mut self,
        img: &RgbImage,
        encoding: Encoding,
        source: &Source,
        family: &str,
    ) -> String {
        let relative = format!(
            "{}/src_{:04}_{}.{}",
            source.project,
            source.index,
            family,
            encoding.extension()
        );
        let path = self.root.join(&relative);
        fs::create_dir_all(path.parent().expect("has parent")).expect("create corpus dir");
        match encoding {
            Encoding::Png => save_png(&path, img),
            Encoding::Jpeg(quality) => save_jpeg(&path, img, quality),
            Encoding::WebP => save_webp(&path, img),
            Encoding::Bmp => save_bmp(&path, img),
            Encoding::Tiff => img
                .save_with_format(&path, ImageFormat::Tiff)
                .expect("failed to write TIFF"),
        }
        self.register(
            &relative,
            img.width(),
            img.height(),
            encoding.name(),
            source,
            family,
        )
    }

    fn save_bytes(
        &mut self,
        bytes: &[u8],
        extension: &str,
        format: &'static str,
        dims: (u32, u32),
        source: &Source,
        family: &str,
    ) -> String {
        let relative = format!(
            "{}/src_{:04}_{}.{}",
            source.project, source.index, family, extension
        );
        let path = self.root.join(&relative);
        fs::create_dir_all(path.parent().expect("has parent")).expect("create corpus dir");
        fs::write(&path, bytes).expect("write corpus file");
        self.register(&relative, dims.0, dims.1, format, source, family)
    }

    fn pair(
        &mut self,
        left: &str,
        right: &str,
        label: PairLabel,
        family: &str,
        source: &Source,
        note: &str,
    ) {
        let pair_id = format!("pair_{:05}", self.corpus.pairs.len() + 1);
        self.corpus.pairs.push(CorpusPair {
            pair_id,
            left_image_id: left.to_owned(),
            right_image_id: right.to_owned(),
            label,
            case_family: family.to_owned(),
            split: Self::split_for(source.index),
            annotation_note: note.replace(',', ";"),
        });
    }
}

fn clamp_u8(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn map_channels(img: &RgbImage, f: impl Fn(f32, f32, f32) -> [f32; 3]) -> RgbImage {
    let mut out = RgbImage::new(img.width(), img.height());
    for (x, y, pixel) in img.enumerate_pixels() {
        let [r, g, b] = f(
            f32::from(pixel[0]),
            f32::from(pixel[1]),
            f32::from(pixel[2]),
        );
        out.put_pixel(x, y, Rgb([clamp_u8(r), clamp_u8(g), clamp_u8(b)]));
    }
    out
}

/// Adds a constant to every channel.
pub fn adjust_brightness(img: &RgbImage, delta: f32) -> RgbImage {
    map_channels(img, |r, g, b| [r + delta, g + delta, b + delta])
}

/// Scales values around mid-gray.
pub fn adjust_contrast(img: &RgbImage, factor: f32) -> RgbImage {
    map_channels(img, |r, g, b| {
        [
            (r - 128.0) * factor + 128.0,
            (g - 128.0) * factor + 128.0,
            (b - 128.0) * factor + 128.0,
        ]
    })
}

/// Scales chroma around the Rec.601 luma.
pub fn saturate(img: &RgbImage, factor: f32) -> RgbImage {
    map_channels(img, |r, g, b| {
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        [
            luma + (r - luma) * factor,
            luma + (g - luma) * factor,
            luma + (b - luma) * factor,
        ]
    })
}

/// Rec.601 grayscale copy stored in an RGB container (R = G = B).
pub fn grayscale_copy(img: &RgbImage) -> RgbImage {
    DynamicImage::ImageLuma8(rgb_to_gray8(img)).to_rgb8()
}

/// Replaces roughly 7 % of the area with content from another image.
pub fn local_edit(img: &RgbImage, patch_source: &RgbImage) -> RgbImage {
    let (width, height) = img.dimensions();
    let patch = if patch_source.dimensions() == (width, height) {
        patch_source.clone()
    } else {
        resize_rgb(patch_source, width, height)
    };
    let mut out = img.clone();
    let (x0, y0) = ((width as f32 * 0.58) as u32, (height as f32 * 0.14) as u32);
    let (pw, ph) = ((width as f32 * 0.26) as u32, (height as f32 * 0.26) as u32);
    for y in y0..(y0 + ph).min(height) {
        for x in x0..(x0 + pw).min(width) {
            out.put_pixel(x, y, *patch.get_pixel(x, y));
        }
    }
    out
}

/// Crops a window shifted by the given fractions and scales it back, imitating
/// the next frame of a burst of the same scene.
pub fn shifted_frame(img: &RgbImage, dx: f32, dy: f32) -> RgbImage {
    let (width, height) = img.dimensions();
    let (cw, ch) = ((width as f32 * 0.92) as u32, (height as f32 * 0.92) as u32);
    let x0 = ((width - cw) as f32 * 0.5 + width as f32 * dx).clamp(0.0, (width - cw) as f32) as u32;
    let y0 =
        ((height - ch) as f32 * 0.5 + height as f32 * dy).clamp(0.0, (height - ch) as f32) as u32;
    let crop = imageops::crop_imm(img, x0, y0, cw, ch).to_image();
    resize_rgb(&crop, width, height)
}

/// Shifts every channel so the image mean equals `target`.
pub fn match_mean_color(img: &RgbImage, target: [f32; 3]) -> RgbImage {
    let mean = mean_color(img);
    map_channels(img, |r, g, b| {
        [
            r + target[0] - mean[0],
            g + target[1] - mean[1],
            b + target[2] - mean[2],
        ]
    })
}

pub fn mean_color(img: &RgbImage) -> [f32; 3] {
    let mut sum = [0f64; 3];
    for pixel in img.pixels() {
        for (channel, total) in sum.iter_mut().enumerate() {
            *total += f64::from(pixel[channel]);
        }
    }
    let count = f64::from(img.width()) * f64::from(img.height());
    [
        (sum[0] / count) as f32,
        (sum[1] / count) as f32,
        (sum[2] / count) as f32,
    ]
}

/// RGBA image whose left/top eighth is fully transparent. `hidden` is stored in
/// the RGB channels of transparent pixels (invisible once composited).
pub fn with_transparent_margin(img: &RgbImage, hidden: Option<[u8; 3]>) -> RgbaImage {
    let (width, height) = img.dimensions();
    let mut out = RgbaImage::new(width, height);
    for (x, y, pixel) in img.enumerate_pixels() {
        let transparent = x < width / 8 || y < height / 8;
        let value = match (transparent, hidden) {
            (true, Some(rgb)) => Rgba([rgb[0], rgb[1], rgb[2], 0]),
            (true, None) => Rgba([pixel[0], pixel[1], pixel[2], 0]),
            (false, _) => Rgba([pixel[0], pixel[1], pixel[2], 255]),
        };
        out.put_pixel(x, y, value);
    }
    out
}

/// Composites straight-alpha RGBA over a solid background.
pub fn composite_over(img: &RgbaImage, background: [u8; 3]) -> RgbImage {
    let mut out = RgbImage::new(img.width(), img.height());
    for (x, y, pixel) in img.enumerate_pixels() {
        let alpha = u32::from(pixel[3]);
        let mut rgb = [0u8; 3];
        for channel in 0..3 {
            rgb[channel] = ((u32::from(pixel[channel]) * alpha
                + u32::from(background[channel]) * (255 - alpha)
                + 127)
                / 255) as u8;
        }
        out.put_pixel(x, y, Rgb(rgb));
    }
    out
}

fn solid(width: u32, height: u32, color: [u8; 3]) -> RgbImage {
    RgbImage::from_pixel(width, height, Rgb(color))
}

/// White page with a few dark horizontal strokes, like a mostly blank screenshot.
fn sparse_page(width: u32, height: u32, seed: u64, strokes: usize) -> RgbImage {
    let mut img = solid(width, height, [255, 255, 255]);
    let mut rng = StdRng::seed_from_u64(seed);
    for _ in 0..strokes {
        let x0 = rng.random_range(10..width / 2);
        let x1 = rng.random_range(width / 2..width - 10);
        let y = rng.random_range(10..height - 10);
        for x in x0..x1 {
            for dy in 0..3 {
                img.put_pixel(x, (y + dy).min(height - 1), Rgb([60, 60, 60]));
            }
        }
    }
    img
}

/// Two soft color blobs on a flat background (heavily blurred content).
fn blurred_blobs(width: u32, height: u32, seed: u64) -> RgbImage {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut img = solid(width, height, [200, 200, 205]);
    for _ in 0..2 {
        let cx = rng.random_range(0.25..0.75) * width as f32;
        let cy = rng.random_range(0.25..0.75) * height as f32;
        let radius = rng.random_range(0.15..0.3) * width as f32;
        let color = [
            rng.random_range(120.0..220.0),
            rng.random_range(120.0..220.0),
            rng.random_range(120.0..220.0),
        ];
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / radius).min(3.0);
            let weight = (-d * d).exp() * 0.5;
            for channel in 0..3 {
                pixel[channel] =
                    clamp_u8(f32::from(pixel[channel]) * (1.0 - weight) + color[channel] * weight);
            }
        }
    }
    img
}

/// Generates the corpus in `dir` and writes `images.csv` and `pairs.csv`.
pub fn generate_corpus(dir: &Path, spec: &CorpusSpec) -> Corpus {
    fs::create_dir_all(dir).expect("create corpus directory");
    let mut builder = Builder {
        root: dir.to_path_buf(),
        corpus: Corpus::default(),
    };

    let (photo_dims, graphic_dims) = ((640u32, 480u32), (800u32, 600u32));
    let mut originals: Vec<String> = Vec::new();
    let mut photo_images: Vec<RgbImage> = Vec::new();

    // ---- natural photo-like bases -------------------------------------------------
    for i in 0..spec.photo_bases {
        let source = Source {
            index: i,
            project: "photo",
        };
        let seed = spec.seed * 1_000 + i as u64;
        let orig = generate_photo(photo_dims.0, photo_dims.1, seed);
        let patch = generate_photo(photo_dims.0, photo_dims.1, seed + 500_000);
        let orig_id = builder.save(&orig, Encoding::Png, &source, "orig");
        originals.push(orig_id.clone());

        let positives: Vec<(String, &str)> = vec![
            (
                builder.save(
                    &resize_rgb(&orig, 320, 240),
                    Encoding::Jpeg(90),
                    &source,
                    "resize_half",
                ),
                "resize_half",
            ),
            (
                builder.save(
                    &resize_rgb(&orig, 448, 336),
                    Encoding::Png,
                    &source,
                    "resize_70",
                ),
                "resize_70",
            ),
            (
                builder.save(
                    &resize_rgb(&orig, 960, 720),
                    Encoding::Jpeg(92),
                    &source,
                    "upscale_150",
                ),
                "upscale_150",
            ),
            (
                builder.save(&orig, Encoding::Jpeg(95), &source, "jpeg_q95"),
                "jpeg_q95",
            ),
            (
                builder.save(&orig, Encoding::Jpeg(70), &source, "jpeg_q70"),
                "jpeg_q70",
            ),
            (
                builder.save(&orig, Encoding::Jpeg(30), &source, "jpeg_q30"),
                "jpeg_q30",
            ),
            (
                builder.save(&orig, Encoding::WebP, &source, "webp_lossless"),
                "format_webp",
            ),
            (
                builder.save(&orig, Encoding::Tiff, &source, "tiff_rgb"),
                "format_tiff",
            ),
            (
                builder.save(&orig, Encoding::Bmp, &source, "bmp"),
                "format_bmp",
            ),
            (
                builder.save(
                    &adjust_brightness(&orig, 18.0),
                    Encoding::Jpeg(92),
                    &source,
                    "bright_plus18",
                ),
                "brightness_shift",
            ),
            (
                builder.save(
                    &adjust_contrast(&orig, 1.15),
                    Encoding::Jpeg(92),
                    &source,
                    "contrast_115",
                ),
                "contrast_shift",
            ),
        ];
        for (id, family) in &positives {
            builder.pair(
                &orig_id,
                id,
                PairLabel::Positive,
                family,
                &source,
                "same content transformed",
            );
        }

        // EXIF-rotated copy: pixels stored rotated, Orientation=6 restores the view.
        let rotated = encode_jpeg_bytes(&rotate90_ccw(&orig), 92);
        let rotated = inject_exif_app1(&rotated, Some(6), Some("TestCam"), None);
        let rot_id = builder.save_bytes(
            &rotated,
            "jpg",
            "jpeg",
            (orig.height(), orig.width()),
            &source,
            "exif_rotated",
        );
        builder.pair(
            &orig_id,
            &rot_id,
            PairLabel::Positive,
            "exif_rotated",
            &source,
            "EXIF orientation 6",
        );

        // Alpha: hidden RGB behind alpha=0 differs but composited result is equal.
        let rgba_black = with_transparent_margin(&orig, Some([0, 0, 0]));
        let rgba_red = with_transparent_margin(&orig, Some([255, 0, 0]));
        let path_black = format!("photo/src_{i:04}_alpha_hidden_black.png");
        let path_red = format!("photo/src_{i:04}_alpha_hidden_red.png");
        save_rgba_png(&dir.join(&path_black), &rgba_black);
        save_rgba_png(&dir.join(&path_red), &rgba_red);
        let black_id = builder.register(
            &path_black,
            orig.width(),
            orig.height(),
            "png",
            &source,
            "alpha_hidden_black",
        );
        let red_id = builder.register(
            &path_red,
            orig.width(),
            orig.height(),
            "png",
            &source,
            "alpha_hidden_red",
        );
        builder.pair(
            &black_id,
            &red_id,
            PairLabel::Positive,
            "alpha_hidden_rgb",
            &source,
            "identical once composited",
        );

        let white_bg = builder.save(
            &composite_over(&rgba_black, [255, 255, 255]),
            Encoding::Jpeg(95),
            &source,
            "alpha_on_white",
        );
        let black_bg = builder.save(
            &composite_over(&rgba_black, [0, 0, 0]),
            Encoding::Jpeg(95),
            &source,
            "alpha_on_black",
        );
        builder.pair(
            &black_id,
            &white_bg,
            PairLabel::HardNegative,
            "alpha_vs_white_background",
            &source,
            "transparent PNG vs flattened copy; suspect allowed",
        );
        builder.pair(
            &black_id,
            &black_bg,
            PairLabel::HardNegative,
            "alpha_vs_black_background",
            &source,
            "transparent PNG vs flattened copy; suspect allowed",
        );

        // Hard negatives built from the same base.
        let gray_id = builder.save(
            &grayscale_copy(&orig),
            Encoding::Png,
            &source,
            "grayscale_copy",
        );
        builder.pair(
            &orig_id,
            &gray_id,
            PairLabel::HardNegative,
            "color_vs_grayscale",
            &source,
            "luminance equal; chroma removed",
        );
        let edit_id = builder.save(
            &local_edit(&orig, &patch),
            Encoding::Png,
            &source,
            "local_edit",
        );
        builder.pair(
            &orig_id,
            &edit_id,
            PairLabel::HardNegative,
            "local_content_change",
            &source,
            "about 7 percent of the area replaced",
        );
        let shift_id = builder.save(
            &shifted_frame(&orig, 0.06, -0.04),
            Encoding::Jpeg(92),
            &source,
            "shifted_frame",
        );
        builder.pair(
            &orig_id,
            &shift_id,
            PairLabel::HardNegative,
            "different_frame_same_scene",
            &source,
            "shifted viewpoint of the same scene",
        );

        // ICC handling on a saturated variant of the base.
        let sat = saturate(&orig, 1.7);
        let sat_id = builder.save(&sat, Encoding::Png, &source, "sat_orig");
        let p3_path = format!("photo/src_{i:04}_icc_p3.png");
        save_png_with_icc(
            &dir.join(&p3_path),
            &srgb_values_to_p3(&sat),
            &display_p3_profile(),
        );
        let p3_id = builder.register(
            &p3_path,
            sat.width(),
            sat.height(),
            "png",
            &source,
            "icc_p3",
        );
        let srgb_jpeg = inject_icc_app2(&encode_jpeg_bytes(&sat, 95), &srgb_profile());
        let srgb_id = builder.save_bytes(
            &srgb_jpeg,
            "jpg",
            "jpeg",
            sat.dimensions(),
            &source,
            "icc_srgb_jpeg",
        );
        builder.pair(
            &p3_id,
            &srgb_id,
            PairLabel::Positive,
            "icc_p3_vs_srgb_tagged",
            &source,
            "same appearance; P3 tagged vs sRGB tagged",
        );
        builder.pair(
            &p3_id,
            &sat_id,
            PairLabel::Positive,
            "icc_p3_vs_untagged_srgb",
            &source,
            "same appearance; sRGB has no profile",
        );
        let mismatch_path = format!("photo/src_{i:04}_icc_same_bytes_p3.png");
        save_png_with_icc(&dir.join(&mismatch_path), &sat, &display_p3_profile());
        let mismatch_id = builder.register(
            &mismatch_path,
            sat.width(),
            sat.height(),
            "png",
            &source,
            "icc_same_bytes_p3",
        );
        builder.pair(
            &mismatch_id,
            &sat_id,
            PairLabel::Uncertain,
            "icc_same_bytes_tag_mismatch",
            &source,
            "identical pixel bytes; only the profile tag differs",
        );

        photo_images.push(orig);
    }

    // Similar dominant colors, different content (needs a second photo).
    for i in 0..spec.photo_bases.saturating_sub(1) {
        let source = Source {
            index: i,
            project: "photo",
        };
        let target = mean_color(&photo_images[i]);
        let toned = match_mean_color(&photo_images[i + 1], target);
        let toned_id = builder.save(&toned, Encoding::Png, &source, "similar_color_other_scene");
        builder.pair(
            &originals[i],
            &toned_id,
            PairLabel::HardNegative,
            "similar_color_different_content",
            &source,
            "mean color matched to a different scene",
        );
    }

    // ---- sparse-background graphic bases ------------------------------------------
    let mut graphic_originals = Vec::new();
    for i in 0..spec.graphic_bases {
        let source = Source {
            index: 1_000 + i,
            project: "graphic",
        };
        let seed = spec.seed * 2_000 + i as u64;
        let orig = generate_sparse_graphic(graphic_dims.0, graphic_dims.1, seed, None);
        let orig_id = builder.save(&orig, Encoding::Png, &source, "orig");
        graphic_originals.push(orig_id.clone());

        let variants: Vec<(String, &str)> = vec![
            (
                builder.save(
                    &resize_rgb(&orig, 400, 300),
                    Encoding::Jpeg(90),
                    &source,
                    "resize_half",
                ),
                "resize_half",
            ),
            (
                builder.save(
                    &resize_rgb(&orig, 560, 420),
                    Encoding::Png,
                    &source,
                    "resize_70",
                ),
                "resize_70",
            ),
            (
                builder.save(&orig, Encoding::Jpeg(70), &source, "jpeg_q70"),
                "jpeg_q70",
            ),
            (
                builder.save(&orig, Encoding::Jpeg(30), &source, "jpeg_q30"),
                "jpeg_q30",
            ),
            (
                builder.save(&orig, Encoding::WebP, &source, "webp_lossless"),
                "format_webp",
            ),
            (
                builder.save(
                    &adjust_brightness(&orig, -15.0),
                    Encoding::Jpeg(92),
                    &source,
                    "bright_minus15",
                ),
                "brightness_shift",
            ),
        ];
        for (id, family) in &variants {
            builder.pair(
                &orig_id,
                id,
                PairLabel::Positive,
                &format!("sparse_{family}"),
                &source,
                "sparse-background image transformed",
            );
        }

        let tiny = generate_sparse_graphic(graphic_dims.0, graphic_dims.1, seed, Some(3));
        let tiny_id = builder.save(&tiny, Encoding::Png, &source, "tiny_detail");
        builder.pair(
            &orig_id,
            &tiny_id,
            PairLabel::Uncertain,
            "sparse_tiny_detail_revision",
            &source,
            "4x8 px mark added; ambiguous revision",
        );
    }
    for i in 0..spec.graphic_bases.saturating_sub(1) {
        let source = Source {
            index: 1_000 + i,
            project: "graphic",
        };
        builder.pair(
            &graphic_originals[i],
            &graphic_originals[i + 1],
            PairLabel::HardNegative,
            "same_layout_different_content",
            &source,
            "shared frame and footer; different interior",
        );
    }

    // ---- low-entropy images -------------------------------------------------------
    let low_entropy_sets = (spec.photo_bases / 2).max(3);
    for i in 0..low_entropy_sets {
        let source = Source {
            index: 2_000 + i,
            project: "lowentropy",
        };
        let seed = spec.seed * 3_000 + i as u64;
        let shade = 120 + (i as u8 % 8) * 10;

        let white_a = builder.save(
            &sparse_page(480, 320, seed, 0),
            Encoding::Png,
            &source,
            "blank_white",
        );
        let white_bmp = builder.save(
            &sparse_page(480, 320, seed, 0),
            Encoding::Bmp,
            &source,
            "blank_white_bmp",
        );
        let marked = builder.save(
            &sparse_page(480, 320, seed, 3),
            Encoding::Png,
            &source,
            "blank_with_marks",
        );
        builder.pair(
            &white_a,
            &white_bmp,
            PairLabel::Positive,
            "low_entropy_same_pixels_cross_format",
            &source,
            "identical decoded pixels",
        );
        builder.pair(
            &white_a,
            &marked,
            PairLabel::HardNegative,
            "low_entropy_blank_vs_marked",
            &source,
            "blank page vs page with a few strokes",
        );

        let marks_a = builder.save(
            &sparse_page(480, 320, seed + 1, 2),
            Encoding::Png,
            &source,
            "sparse_strokes_a",
        );
        let marks_b = builder.save(
            &sparse_page(480, 320, seed + 2, 2),
            Encoding::Png,
            &source,
            "sparse_strokes_b",
        );
        builder.pair(
            &marks_a,
            &marks_b,
            PairLabel::HardNegative,
            "low_entropy_sparse_strokes",
            &source,
            "different strokes on blank pages",
        );

        // Equal luma, different hue: a luminance-only matcher sees the same image.
        let red = builder.save(
            &solid(320, 240, [200, 60, 60]),
            Encoding::Png,
            &source,
            "solid_red",
        );
        let green = builder.save(
            &solid(320, 240, [60, 131, 60]),
            Encoding::Png,
            &source,
            "solid_green_equal_luma",
        );
        builder.pair(
            &red,
            &green,
            PairLabel::HardNegative,
            "low_entropy_solid_equal_luma",
            &source,
            "same luminance; different hue",
        );

        let gray_a = builder.save(
            &solid(320, 240, [shade, shade, shade]),
            Encoding::Png,
            &source,
            "solid_gray_a",
        );
        let gray_b = builder.save(
            &solid(320, 240, [shade + 3, shade + 3, shade + 3]),
            Encoding::Png,
            &source,
            "solid_gray_b",
        );
        builder.pair(
            &gray_a,
            &gray_b,
            PairLabel::HardNegative,
            "low_entropy_solid_near_gray",
            &source,
            "two flat images three levels apart",
        );

        let blobs_a = builder.save(
            &blurred_blobs(360, 270, seed + 10),
            Encoding::Png,
            &source,
            "blobs_a",
        );
        let blobs_b = builder.save(
            &blurred_blobs(360, 270, seed + 11),
            Encoding::Png,
            &source,
            "blobs_b",
        );
        builder.pair(
            &blobs_a,
            &blobs_b,
            PairLabel::HardNegative,
            "low_entropy_blurred_blobs",
            &source,
            "different soft blobs",
        );
    }

    // ---- easy negatives -----------------------------------------------------------
    let mut rng = StdRng::seed_from_u64(spec.seed ^ 0xE45E);
    let pool: Vec<String> = originals
        .iter()
        .chain(graphic_originals.iter())
        .cloned()
        .collect();
    let easy_target = (spec.photo_bases + spec.graphic_bases).max(4);
    let mut made = 0;
    while made < easy_target && pool.len() > 1 {
        let a = rng.random_range(0..pool.len());
        let b = rng.random_range(0..pool.len());
        // Keep easy negatives truly unrelated: different base images, mixed kinds.
        let same_kind = (a < originals.len()) == (b < originals.len());
        if a == b || (same_kind && (a as i64 - b as i64).abs() == 1) {
            continue;
        }
        let source = Source {
            index: a,
            project: "mixed",
        };
        builder.pair(
            &pool[a],
            &pool[b],
            PairLabel::EasyNegative,
            "unrelated_images",
            &source,
            "different base images",
        );
        made += 1;
    }

    fs::write(dir.join("images.csv"), builder.corpus.images_csv()).expect("write images.csv");
    fs::write(dir.join("pairs.csv"), builder.corpus.pairs_csv()).expect("write pairs.csv");
    builder.corpus
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_spec() -> CorpusSpec {
        CorpusSpec {
            photo_bases: 3,
            graphic_bases: 3,
            seed: 3,
        }
    }

    #[test]
    fn corpus_covers_every_required_family() {
        let dir = tempfile::tempdir().unwrap();
        let corpus = generate_corpus(dir.path(), &small_spec());
        let families: std::collections::BTreeSet<&str> = corpus
            .pairs
            .iter()
            .map(|pair| pair.case_family.as_str())
            .collect();
        for required in [
            "resize_half",
            "format_webp",
            "format_tiff",
            "jpeg_q30",
            "brightness_shift",
            "exif_rotated",
            "sparse_resize_half",
            "icc_p3_vs_srgb_tagged",
            "alpha_hidden_rgb",
            "color_vs_grayscale",
            "alpha_vs_white_background",
            "same_layout_different_content",
            "similar_color_different_content",
            "different_frame_same_scene",
            "local_content_change",
            "low_entropy_solid_equal_luma",
            "low_entropy_blank_vs_marked",
            "low_entropy_same_pixels_cross_format",
            "unrelated_images",
        ] {
            assert!(families.contains(required), "missing family {required}");
        }
        assert!(corpus.count(PairLabel::Positive) > 20);
        assert!(corpus.count(PairLabel::HardNegative) > 20);
    }

    #[test]
    fn manifests_reference_existing_files_and_unique_ids() {
        let dir = tempfile::tempdir().unwrap();
        let corpus = generate_corpus(dir.path(), &small_spec());
        let mut ids = std::collections::BTreeSet::new();
        for image in &corpus.images {
            assert!(dir.path().join(&image.relative_path).is_file());
            assert!(ids.insert(image.image_id.clone()), "duplicate id");
            assert_eq!(image.sha256.len(), 64);
        }
        for pair in &corpus.pairs {
            assert!(ids.contains(&pair.left_image_id));
            assert!(ids.contains(&pair.right_image_id));
            assert_ne!(pair.left_image_id, pair.right_image_id);
            assert!(!pair.annotation_note.contains(','));
        }
        let images_csv = fs::read_to_string(dir.path().join("images.csv")).unwrap();
        assert!(images_csv.starts_with("image_id,relative_path,sha256,width,height,format,"));
        let pairs_csv = fs::read_to_string(dir.path().join("pairs.csv")).unwrap();
        assert!(pairs_csv.starts_with("pair_id,left_image_id,right_image_id,label,case_family,"));
    }

    #[test]
    fn generation_is_deterministic() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let first = generate_corpus(a.path(), &small_spec());
        let second = generate_corpus(b.path(), &small_spec());
        assert_eq!(first.images_csv(), second.images_csv());
        assert_eq!(first.pairs_csv(), second.pairs_csv());
    }

    #[test]
    fn equal_luma_solids_really_share_luminance() {
        let red = [200u8, 60, 60];
        let green = [60u8, 131, 60];
        let luma = |c: [u8; 3]| {
            0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])
        };
        assert!((luma(red) - luma(green)).abs() < 0.6);
    }

    #[test]
    fn alpha_variants_composite_to_identical_pixels() {
        let img = generate_photo(64, 48, 1);
        let black = composite_over(
            &with_transparent_margin(&img, Some([0, 0, 0])),
            [255, 255, 255],
        );
        let red = composite_over(
            &with_transparent_margin(&img, Some([255, 0, 0])),
            [255, 255, 255],
        );
        assert_eq!(black, red);
    }
}
