//! Deterministic, reference-based duplicate grouping.

use std::collections::{BTreeMap, HashSet};

use crate::cache::CachedFile;
use crate::config::ScanConfig;
use crate::pixel::compare_full_pixels;
use crate::rank::cmp_quality_with;
use crate::types::{Group, GroupId, MatchKind, Member};

use super::matcher::{CandidateIndex, verify_near};

/// Builds duplicate groups in quality order.
///
/// Each reference queries the BK-tree directly, then verifies only its own
/// candidates. This avoids materializing a dense all-pairs graph for large
/// duplicate buckets and never performs transitive/connected-component grouping.
pub fn build_groups(files: &[CachedFile], cfg: &ScanConfig) -> Vec<Group> {
    if files.len() < 2 {
        return Vec::new();
    }

    let candidate_index = CandidateIndex::new(files);

    // Byte-identical files are recognized by (size, full BLAKE3 hash).
    let mut exact_buckets: BTreeMap<(u64, [u8; 32]), Vec<usize>> = BTreeMap::new();
    for (index, file) in files.iter().enumerate() {
        if let Some(hash) = file.full_hash {
            exact_buckets
                .entry((file.info.size, hash))
                .or_default()
                .push(index);
        }
    }

    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by(|left, right| {
        cmp_quality_with(&files[*left].info, &files[*right].info, cfg.mtime_tie_break)
    });
    let mut order_position = vec![0usize; files.len()];
    for (position, &index) in order.iter().enumerate() {
        order_position[index] = position;
    }

    let mut consumed = HashSet::new();
    let mut groups = Vec::new();
    let mut next_id = 1u64;

    for &reference in &order {
        if consumed.contains(&reference) {
            continue;
        }

        let reference_file = &files[reference];
        let mut candidate_indices =
            candidate_index.matching_indices(reference_file.dhash64, cfg.max_dist);
        if let Some(hash) = reference_file.full_hash
            && let Some(exact) = exact_buckets.get(&(reference_file.info.size, hash))
        {
            candidate_indices.extend(exact.iter().copied());
        }
        candidate_indices.sort_unstable_by_key(|index| order_position[*index]);
        candidate_indices.dedup();

        let mut matched = Vec::new();
        let mut matched_indices = Vec::new();
        for candidate in candidate_indices {
            if candidate == reference || consumed.contains(&candidate) {
                continue;
            }

            let candidate_file = &files[candidate];
            let same_bytes = reference_file.info.size == candidate_file.info.size
                && reference_file.full_hash.is_some()
                && reference_file.full_hash == candidate_file.full_hash;
            let kind = if same_bytes {
                MatchKind::Exact
            } else if !verify_near(reference_file, candidate_file, cfg) {
                continue;
            } else if compare_full_pixels(
                &reference_file.info.path,
                &candidate_file.info.path,
                cfg.mem_budget_bytes,
            )
            .unwrap_or(false)
            {
                MatchKind::SamePixels
            } else {
                MatchKind::Near
            };

            let dist64 = (reference_file.dhash64 ^ candidate_file.dhash64).count_ones();
            matched.push(Member {
                file: candidate_file.info.id,
                kind,
                dist64: (kind == MatchKind::Near).then_some(dist64),
            });
            matched_indices.push(candidate);
        }

        if matched.is_empty() {
            continue;
        }
        consumed.insert(reference);
        consumed.extend(matched_indices);

        let mut members = Vec::with_capacity(matched.len() + 1);
        members.push(Member {
            file: reference_file.info.id,
            kind: MatchKind::Reference,
            dist64: None,
        });
        members.extend(matched);
        groups.push(Group {
            id: GroupId(next_id),
            members,
        });
        next_id += 1;
    }

    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FileId, FileInfo};
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    fn file(id: u64, width: u32, height: u32, gray: u8) -> CachedFile {
        CachedFile {
            info: FileInfo {
                id: FileId(id),
                path: PathBuf::from(format!("{id}.png")),
                size: 100 + id,
                mtime: UNIX_EPOCH + Duration::from_secs(id),
                width,
                height,
                has_exif: false,
                ext: "png".into(),
            },
            dhash64: 0,
            dhash256: [0; 32],
            gray256: Box::new([gray; 256 * 256]),
            full_hash: None,
        }
    }

    fn next_random(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *state
    }

    fn generated_files() -> Vec<CachedFile> {
        let bases = [
            0u64,
            u64::MAX,
            0xaaaa_aaaa_aaaa_aaaa,
            0x5555_5555_5555_5555,
            0x0000_ffff_0000_ffff,
            0xffff_0000_ffff_0000,
        ];
        let mut state = 0x8c67_2a91_4d3e_5f01;
        let mut files = Vec::new();

        for (cluster, base) in bases.into_iter().enumerate() {
            for variant in 0..5u64 {
                let id = cluster as u64 * 10 + variant + 1;
                let gray = (cluster as u8 * 35) + (next_random(&mut state) % 7) as u8;
                let mut candidate = file(
                    id,
                    1600 + variant as u32 * 100,
                    1200 + variant as u32 * 75,
                    gray,
                );
                candidate.info.size = 50_000 + next_random(&mut state) % 70_000;
                candidate.dhash64 = base ^ (1 << (next_random(&mut state) % 8));
                let byte = (next_random(&mut state) % 4) as usize;
                let bit = (next_random(&mut state) % 8) as u8;
                candidate.dhash256[byte] ^= 1 << bit;
                files.push(candidate);
            }
        }

        files
    }

    #[test]
    fn exact_hash_group_and_highest_resolution_is_reference() {
        let mut low = file(1, 100, 100, 42);
        let mut high = file(2, 200, 200, 42);
        low.full_hash = Some([7; 32]);
        high.full_hash = Some([7; 32]);
        low.info.size = 4096;
        high.info.size = 4096;
        let groups = build_groups(&[low, high], &ScanConfig::new(vec![]));
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members[0].file, FileId(2));
        assert_eq!(groups[0].members[1].kind, MatchKind::Exact);
    }

    #[test]
    fn same_pixels_across_formats_are_classified_separately() {
        use image::{DynamicImage, ImageBuffer, Rgb};
        use tempfile::tempdir;

        let dir = tempdir().unwrap();
        let png = dir.path().join("same.png");
        let tiff = dir.path().join("same.tiff");
        let pixels: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(32, 24, |x, y| {
            Rgb([(x * 7) as u8, (y * 9) as u8, ((x + y) * 3) as u8])
        });
        DynamicImage::ImageRgb8(pixels).save(&png).unwrap();
        image::open(&png).unwrap().save(&tiff).unwrap();

        let mut a = cached_path_file(1, &png);
        let mut b = cached_path_file(2, &tiff);
        a.dhash64 = 123;
        b.dhash64 = 123;
        a.dhash256 = [9; 32];
        b.dhash256 = [9; 32];
        a.gray256 = Box::new([80; 256 * 256]);
        b.gray256 = Box::new([80; 256 * 256]);

        let mut cfg = ScanConfig::new(vec![]);
        cfg.mem_budget_bytes = 16 * 1024 * 1024;
        let groups = build_groups(&[a, b], &cfg);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members[1].kind, MatchKind::SamePixels);

        fn cached_path_file(id: u64, path: &std::path::Path) -> CachedFile {
            use std::fs;
            use std::time::SystemTime;
            let metadata = fs::metadata(path).unwrap();
            CachedFile {
                info: FileInfo {
                    id: FileId(id),
                    path: path.to_path_buf(),
                    size: metadata.len(),
                    mtime: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    width: 32,
                    height: 24,
                    has_exif: false,
                    ext: path
                        .extension()
                        .unwrap()
                        .to_string_lossy()
                        .to_ascii_lowercase(),
                },
                dhash64: 0,
                dhash256: [0; 32],
                gray256: Box::new([0; 256 * 256]),
                full_hash: None,
            }
        }
    }

    #[test]
    fn grouping_is_deterministic_and_every_member_matches_its_reference() {
        let mut files = Vec::new();
        let bases = [
            0u64,
            0x0000_0000_0000_ffff,
            0x0000_ffff_0000_0000,
            0xffff_0000_0000_0000,
        ];

        for (cluster, base) in bases.into_iter().enumerate() {
            for variant in 0..4u64 {
                let mut candidate = file((cluster as u64) * 10 + variant + 1, 2000, 1500, 80);
                candidate.dhash64 = base ^ (1u64 << variant);
                candidate.info.size = 100_000 + variant;
                files.push(candidate);
            }
        }

        let mut cfg = ScanConfig::new(vec![]);
        cfg.max_dist = 2;
        cfg.dist256_mult = 4;
        cfg.block_max = 8.5;

        let groups = build_groups(&files, &cfg);
        assert_eq!(groups.len(), 4);
        assert!(groups.iter().all(|group| group.members.len() == 4));

        let by_id = files
            .iter()
            .map(|file| (file.info.id, file))
            .collect::<std::collections::HashMap<_, _>>();
        for group in &groups {
            let reference = by_id[&group.members[0].file];
            for member in group.members.iter().skip(1) {
                let candidate = by_id[&member.file];
                assert!(
                    verify_near(reference, candidate, &cfg),
                    "member {:?} does not directly match reference {:?}",
                    member.file,
                    group.members[0].file
                );
            }
        }

        for offset in 0..files.len() {
            let mut permuted = files.clone();
            permuted.rotate_left(offset);
            assert_eq!(
                build_groups(&permuted, &cfg),
                groups,
                "grouping changed after rotating input by {offset}"
            );
        }

        let mut reversed = files.clone();
        reversed.reverse();
        assert_eq!(build_groups(&reversed, &cfg), groups);
    }

    #[test]
    fn generated_groups_preserve_batch_invariants_across_input_orders() {
        let files = generated_files();
        let mut cfg = ScanConfig::new(vec![]);
        cfg.max_dist = 2;
        cfg.dist256_mult = 4;
        cfg.block_max = 8.5;

        let expected = build_groups(&files, &cfg);
        assert_eq!(expected.len(), 6);
        assert!(expected.iter().all(|group| group.members.len() == 5));

        let by_id = files
            .iter()
            .map(|file| (file.info.id, file))
            .collect::<std::collections::HashMap<_, _>>();
        for seed in 0..16u64 {
            let mut permutation = files.clone();
            let mut state = seed + 1;
            for index in (1..permutation.len()).rev() {
                let other = (next_random(&mut state) as usize) % (index + 1);
                permutation.swap(index, other);
            }

            let groups = build_groups(&permutation, &cfg);
            assert_eq!(groups, expected, "different groups for permutation {seed}");

            let mut members = HashSet::new();
            for group in &groups {
                assert!(group.members.len() >= 2);
                let reference = by_id[&group.members[0].file];
                assert_eq!(group.members[0].kind, MatchKind::Reference);
                assert!(
                    members.insert(group.members[0].file),
                    "reference appears twice"
                );
                for member in group.members.iter().skip(1) {
                    let candidate = by_id[&member.file];
                    assert!(members.insert(member.file), "file appears in two groups");
                    assert!(
                        cmp_quality_with(&reference.info, &candidate.info, cfg.mtime_tie_break)
                            != std::cmp::Ordering::Greater,
                        "reference is lower quality than {:?}",
                        member.file
                    );
                    assert!(
                        verify_near(reference, candidate, &cfg),
                        "member {:?} does not match reference {:?}",
                        member.file,
                        group.members[0].file
                    );
                }
            }
            assert_eq!(members.len(), files.len());
        }
    }

    #[test]
    fn no_transitive_grouping() {
        let mut a = file(1, 200, 200, 10);
        let mut b = file(2, 200, 200, 10);
        let mut c = file(3, 200, 200, 10);
        // A-B and B-C are allowed near edges; A-C is deliberately outside.
        a.info.size = 300;
        b.info.size = 200;
        c.info.size = 100;
        a.dhash64 = 0;
        b.dhash64 = 1;
        c.dhash64 = 3;
        b.dhash256[0] = 1;
        c.dhash256[0] = 3;
        let mut cfg = ScanConfig::new(vec![]);
        cfg.max_dist = 1;
        cfg.dist256_mult = 4;
        cfg.block_max = 8.5;
        let groups = build_groups(&[a, b, c], &cfg);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members.len(), 2);
        assert_eq!(groups[0].members[0].file, FileId(1));
        assert_eq!(groups[0].members[1].file, FileId(2));
    }
}
