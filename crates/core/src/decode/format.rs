//! Container detection from the first bytes of a file (never from the extension).

/// Number of leading bytes [`sniff`] needs to recognise every supported format.
pub const SNIFF_LEN: usize = 32;

/// Image containers DupDit recognises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Jpeg,
    Png,
    Tiff,
    Webp,
    Bmp,
    Avif,
}

impl ImageFormat {
    /// Short lowercase name used in skip reasons and logs.
    pub const fn name(self) -> &'static str {
        match self {
            ImageFormat::Jpeg => "JPEG",
            ImageFormat::Png => "PNG",
            ImageFormat::Tiff => "TIFF",
            ImageFormat::Webp => "WebP",
            ImageFormat::Bmp => "BMP",
            ImageFormat::Avif => "AVIF",
        }
    }
}

/// Identifies the container from `header` (the first bytes of the file).
pub fn sniff(header: &[u8]) -> Option<ImageFormat> {
    if header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageFormat::Jpeg);
    }
    if header.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(ImageFormat::Png);
    }
    // Classic TIFF (42) and BigTIFF (43), both byte orders.
    if header.starts_with(&[b'I', b'I', 42, 0])
        || header.starts_with(&[b'M', b'M', 0, 42])
        || header.starts_with(&[b'I', b'I', 43, 0])
        || header.starts_with(&[b'M', b'M', 0, 43])
    {
        return Some(ImageFormat::Tiff);
    }
    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return Some(ImageFormat::Webp);
    }
    if header.starts_with(b"BM") {
        return Some(ImageFormat::Bmp);
    }
    if header.len() >= 12 && &header[4..8] == b"ftyp" {
        let brand = &header[8..12];
        if brand == b"avif" || brand == b"avis" {
            return Some(ImageFormat::Avif);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_each_container_by_magic_bytes() {
        assert_eq!(
            sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            sniff(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]),
            Some(ImageFormat::Png)
        );
        assert_eq!(sniff(b"II*\0\x08\0\0\0"), Some(ImageFormat::Tiff));
        assert_eq!(sniff(b"MM\0*\0\0\0\x08"), Some(ImageFormat::Tiff));
        assert_eq!(sniff(b"II+\0\x08\0\0\0"), Some(ImageFormat::Tiff));
        assert_eq!(sniff(b"RIFF\x10\0\0\0WEBPVP8 "), Some(ImageFormat::Webp));
        assert_eq!(sniff(b"BM\x36\0\0\0\0\0\0\0"), Some(ImageFormat::Bmp));
        assert_eq!(
            sniff(b"\0\0\0\x1cftypavif\0\0\0\0"),
            Some(ImageFormat::Avif)
        );
    }

    #[test]
    fn rejects_unknown_short_and_misleading_headers() {
        assert_eq!(sniff(b""), None);
        assert_eq!(sniff(b"GIF89a"), None);
        assert_eq!(sniff(b"RIFF\x10\0\0\0WAVEfmt "), None);
        assert_eq!(sniff(b"\0\0\0\x1cftypheic\0\0\0\0"), None);
        assert_eq!(sniff(b"%PDF-1.7"), None);
    }
}
