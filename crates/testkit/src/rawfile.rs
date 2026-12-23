//! Hand-assembled image files for layouts the encoders in `image`, `png` and
//! `tiff` cannot produce: tiled or 1-bit TIFFs with chosen metadata, and
//! Adam7-interlaced PNGs. Pixel data is stored uncompressed.

/// How the pixels of a generated TIFF are split into chunks.
#[derive(Debug, Clone, Copy)]
pub enum TiffLayout {
    Strips { rows_per_strip: u32 },
    Tiles { tile_w: u32, tile_h: u32 },
}

/// Description of a little-endian, uncompressed, single-channel TIFF.
#[derive(Debug, Clone)]
pub struct GrayTiffSpec {
    pub width: u32,
    pub height: u32,
    /// 1 or 8.
    pub bits: u8,
    /// Photometric interpretation 0 (WhiteIsZero) instead of 1 (BlackIsZero).
    pub white_is_zero: bool,
    pub layout: TiffLayout,
    pub orientation: Option<u16>,
    pub make: Option<&'static str>,
    pub date_time_original: Option<&'static str>,
}

impl GrayTiffSpec {
    pub fn new(width: u32, height: u32, bits: u8, layout: TiffLayout) -> Self {
        Self {
            width,
            height,
            bits,
            white_is_zero: false,
            layout,
            orientation: None,
            make: None,
            date_time_original: None,
        }
    }
}

const SHORT: u16 = 3;
const LONG: u16 = 4;
const ASCII: u16 = 2;

struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    value: [u8; 4],
}

fn short(tag: u16, v: u16) -> Entry {
    let mut value = [0u8; 4];
    value[..2].copy_from_slice(&v.to_le_bytes());
    Entry {
        tag,
        kind: SHORT,
        count: 1,
        value,
    }
}

fn long(tag: u16, v: u32) -> Entry {
    Entry {
        tag,
        kind: LONG,
        count: 1,
        value: v.to_le_bytes(),
    }
}

/// Builds the TIFF. `sample(x, y)` returns the raw stored sample: `0..=255`
/// for 8-bit images, and `0` or `1` for 1-bit images.
pub fn build_gray_tiff(spec: &GrayTiffSpec, sample: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    assert!(
        spec.bits == 1 || spec.bits == 8,
        "only 1 and 8 bits are generated"
    );

    let (chunk_w, chunk_h) = match spec.layout {
        TiffLayout::Strips { rows_per_strip } => (spec.width, rows_per_strip),
        TiffLayout::Tiles { tile_w, tile_h } => (tile_w, tile_h),
    };
    let across = spec.width.div_ceil(chunk_w);
    let down = spec.height.div_ceil(chunk_h);

    // Pixel data per chunk. Edge tiles are padded to the full tile size, edge
    // strips are cut short.
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    for cy in 0..down {
        for cx in 0..across {
            let x0 = cx * chunk_w;
            let y0 = cy * chunk_h;
            let rows = match spec.layout {
                TiffLayout::Strips { .. } => chunk_h.min(spec.height - y0),
                TiffLayout::Tiles { .. } => chunk_h,
            };
            let row_bytes = (chunk_w as usize * usize::from(spec.bits)).div_ceil(8);
            let mut data = vec![0u8; row_bytes * rows as usize];
            for r in 0..rows {
                for c in 0..chunk_w {
                    let (x, y) = (x0 + c, y0 + r);
                    if x >= spec.width || y >= spec.height {
                        continue;
                    }
                    let v = sample(x, y);
                    let row = &mut data[r as usize * row_bytes..][..row_bytes];
                    if spec.bits == 8 {
                        row[c as usize] = v;
                    } else if v != 0 {
                        row[c as usize / 8] |= 0x80 >> (c % 8);
                    }
                }
            }
            chunks.push(data);
        }
    }

    let mut entries = vec![
        long(256, spec.width),
        long(257, spec.height),
        short(258, u16::from(spec.bits)),
        short(259, 1),
        short(262, if spec.white_is_zero { 0 } else { 1 }),
        short(277, 1),
    ];
    if let Some(o) = spec.orientation {
        entries.push(short(274, o));
    }

    // Placeholders whose offsets are patched once the layout is known.
    let (offsets_tag, counts_tag) = match spec.layout {
        TiffLayout::Strips { rows_per_strip } => {
            entries.push(long(278, rows_per_strip));
            (273u16, 279u16)
        }
        TiffLayout::Tiles { tile_w, tile_h } => {
            entries.push(long(322, tile_w));
            entries.push(long(323, tile_h));
            (324, 325)
        }
    };
    entries.push(Entry {
        tag: offsets_tag,
        kind: LONG,
        count: chunks.len() as u32,
        value: [0; 4],
    });
    entries.push(Entry {
        tag: counts_tag,
        kind: LONG,
        count: chunks.len() as u32,
        value: [0; 4],
    });
    if spec.make.is_some() {
        entries.push(Entry {
            tag: 271,
            kind: ASCII,
            count: 0,
            value: [0; 4],
        });
    }
    if spec.date_time_original.is_some() {
        entries.push(Entry {
            tag: 34665,
            kind: LONG,
            count: 1,
            value: [0; 4],
        });
    }
    entries.sort_by_key(|e| e.tag);

    let ifd_len = 2 + entries.len() * 12 + 4;
    let data_start = 8 + ifd_len;
    let mut blob: Vec<u8> = Vec::new();
    let place = |blob: &mut Vec<u8>, bytes: &[u8]| -> u32 {
        if blob.len() % 2 == 1 {
            blob.push(0);
        }
        let offset = (data_start + blob.len()) as u32;
        blob.extend_from_slice(bytes);
        offset
    };

    let chunk_offsets: Vec<u32> = chunks.iter().map(|c| place(&mut blob, c)).collect();
    let chunk_counts: Vec<u32> = chunks.iter().map(|c| c.len() as u32).collect();
    let to_bytes = |v: &[u32]| -> Vec<u8> { v.iter().flat_map(|n| n.to_le_bytes()).collect() };

    for entry in &mut entries {
        match entry.tag {
            t if t == offsets_tag => {
                entry.value = if chunk_offsets.len() == 1 {
                    chunk_offsets[0].to_le_bytes()
                } else {
                    place(&mut blob, &to_bytes(&chunk_offsets)).to_le_bytes()
                };
            }
            t if t == counts_tag => {
                entry.value = if chunk_counts.len() == 1 {
                    chunk_counts[0].to_le_bytes()
                } else {
                    place(&mut blob, &to_bytes(&chunk_counts)).to_le_bytes()
                };
            }
            271 => {
                let mut text = spec.make.unwrap().as_bytes().to_vec();
                text.push(0);
                entry.count = text.len() as u32;
                entry.value = place(&mut blob, &text).to_le_bytes();
            }
            34665 => {
                let mut text = spec.date_time_original.unwrap().as_bytes().to_vec();
                text.push(0);
                let text_offset = place(&mut blob, &text);
                let mut sub = Vec::new();
                sub.extend_from_slice(&1u16.to_le_bytes());
                sub.extend_from_slice(&0x9003u16.to_le_bytes());
                sub.extend_from_slice(&ASCII.to_le_bytes());
                sub.extend_from_slice(&(text.len() as u32).to_le_bytes());
                sub.extend_from_slice(&text_offset.to_le_bytes());
                sub.extend_from_slice(&0u32.to_le_bytes());
                entry.value = place(&mut blob, &sub).to_le_bytes();
            }
            _ => {}
        }
    }

    let mut out = Vec::with_capacity(data_start + blob.len());
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&8u32.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for e in &entries {
        out.extend_from_slice(&e.tag.to_le_bytes());
        out.extend_from_slice(&e.kind.to_le_bytes());
        out.extend_from_slice(&e.count.to_le_bytes());
        out.extend_from_slice(&e.value);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&blob);
    out
}

/// Builds an 8-bit grayscale PNG with Adam7 interlacing and stored (uncompressed)
/// deflate blocks. `sample(x, y)` gives the pixel value.
pub fn build_interlaced_gray_png(
    width: u32,
    height: u32,
    sample: impl Fn(u32, u32) -> u8,
) -> Vec<u8> {
    // (x start, y start, x step, y step) for the seven Adam7 passes.
    const PASSES: [(u32, u32, u32, u32); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];

    let mut raw = Vec::new();
    for (x0, y0, dx, dy) in PASSES {
        if x0 >= width || y0 >= height {
            continue;
        }
        let mut y = y0;
        while y < height {
            raw.push(0); // filter type: None
            let mut x = x0;
            while x < width {
                raw.push(sample(x, y));
                x += dx;
            }
            y += dy;
        }
    }

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 0, 0, 0, 1]); // depth, gray, deflate, filter, Adam7
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    push_chunk(&mut out, b"IEND", &[]);
    out
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(65_535).peekable();
    if blocks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let len = block.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
