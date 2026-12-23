use std::cmp::Ordering;

use crate::config::MtimeTieBreak;
use crate::types::FileInfo;

/// Strict total quality ordering between two images.
///
/// `Ordering::Less` means `a` is better than `b` and should appear further left
/// (the best image sits at column 0 as the group reference).
///
/// Order (SPEC 4.7):
/// 1. Resolution (`width * height`, EXIF-normalized) descending
/// 2. File size descending
/// 3. Has camera EXIF (`true` before `false`)
/// 4. Modification time (configurable tie-break, older first by default)
/// 5. Path ascending (guarantees a stable total order for distinct paths)
pub fn cmp_quality_with(a: &FileInfo, b: &FileInfo, tie_break: MtimeTieBreak) -> Ordering {
    b.pixels()
        .cmp(&a.pixels())
        .then_with(|| b.size.cmp(&a.size))
        .then_with(|| b.has_exif.cmp(&a.has_exif))
        .then_with(|| match tie_break {
            MtimeTieBreak::OlderFirst => a.mtime.cmp(&b.mtime),
            MtimeTieBreak::NewerFirst => b.mtime.cmp(&a.mtime),
        })
        .then_with(|| a.path.cmp(&b.path))
}

/// Default quality ordering using [`MtimeTieBreak::OlderFirst`].
pub fn cmp_quality(a: &FileInfo, b: &FileInfo) -> Ordering {
    cmp_quality_with(a, b, MtimeTieBreak::OlderFirst)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::types::FileId;

    fn info(id: u64, path: &str, w: u32, h: u32, size: u64, exif: bool, secs: u64) -> FileInfo {
        FileInfo {
            id: FileId(id),
            path: PathBuf::from(path),
            size,
            mtime: UNIX_EPOCH + Duration::from_secs(secs),
            width: w,
            height: h,
            has_exif: exif,
            ext: "jpg".to_string(),
        }
    }

    #[test]
    fn resolution_beats_size_and_exif() {
        let large_webp = info(1, "a.webp", 2000, 1500, 100_000, false, 200);
        let smaller_jpg = info(2, "b.jpg", 1200, 900, 500_000, true, 100);
        assert_eq!(cmp_quality(&large_webp, &smaller_jpg), Ordering::Less);
        assert_eq!(cmp_quality(&smaller_jpg, &large_webp), Ordering::Greater);
    }

    #[test]
    fn size_breaks_resolution_tie() {
        let heavier = info(1, "a.png", 1000, 1000, 300_000, false, 200);
        let lighter = info(2, "b.jpg", 1000, 1000, 120_000, true, 100);
        assert_eq!(cmp_quality(&heavier, &lighter), Ordering::Less);
    }

    #[test]
    fn exif_breaks_resolution_and_size_tie() {
        let with_exif = info(1, "z.jpg", 1000, 1000, 120_000, true, 200);
        let no_exif = info(2, "a.jpg", 1000, 1000, 120_000, false, 100);
        assert_eq!(cmp_quality(&with_exif, &no_exif), Ordering::Less);
    }

    #[test]
    fn mtime_and_path_guarantee_total_order() {
        let older = info(1, "z.jpg", 1000, 1000, 120_000, false, 100);
        let newer = info(2, "a.jpg", 1000, 1000, 120_000, false, 200);
        assert_eq!(
            cmp_quality_with(&older, &newer, MtimeTieBreak::OlderFirst),
            Ordering::Less
        );
        assert_eq!(
            cmp_quality_with(&older, &newer, MtimeTieBreak::NewerFirst),
            Ordering::Greater
        );

        let p1 = info(1, "a.jpg", 1000, 1000, 120_000, false, 100);
        let p2 = info(2, "b.jpg", 1000, 1000, 120_000, false, 100);
        assert_eq!(cmp_quality(&p1, &p2), Ordering::Less);
    }
}
