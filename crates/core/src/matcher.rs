//! Candidate generation and strict verification for near-duplicate images.
//!
//! Candidate generation uses BK-tree Hamming search over unique 64-bit dHashes.
//! File indices are bucketed by hash so repeated hashes are never collapsed.
//! Candidate pairs are always verified against all three SPEC gates.

use std::collections::{BTreeMap, btree_map::Entry};

use crate::bk_tree::{BKTree, Metric};
use crate::cache::CachedFile;
use crate::config::ScanConfig;

/// Returns the Hamming distance between two 256-bit hashes.
pub fn hamming256(a: &[u8; 32], b: &[u8; 32]) -> u32 {
    a.iter()
        .zip(b)
        .map(|(left, right)| (left ^ right).count_ones())
        .sum()
}

/// Returns true when the aspect-ratio difference is within the configured tolerance.
/// The reference image (first argument) supplies the denominator, as in SPEC §5.5.
pub fn aspect_ratio_matches(a: &CachedFile, b: &CachedFile, tolerance: f64) -> bool {
    let lhs = u64::from(a.info.width) * u64::from(b.info.height);
    let rhs = u64::from(b.info.width) * u64::from(a.info.height);
    let scale = lhs;
    if scale == 0 {
        return false;
    }
    lhs.abs_diff(rhs) as f64 <= tolerance.max(0.0) * scale as f64
}

/// Computes the largest mean absolute grayscale difference across the 64×64
/// grid of 4×4 blocks in the normalized 256×256 images.
pub fn max_block_mean_difference(a: &[u8; 256 * 256], b: &[u8; 256 * 256]) -> f64 {
    let mut largest = 0.0f64;
    for block_y in 0..64 {
        for block_x in 0..64 {
            let mut total = 0u32;
            for dy in 0..4 {
                let row = (block_y * 4 + dy) * 256 + block_x * 4;
                for dx in 0..4 {
                    total += u32::from(a[row + dx].abs_diff(b[row + dx]));
                }
            }
            largest = largest.max(total as f64 / 16.0);
        }
    }
    largest
}

/// Verifies all three near-duplicate conditions from SPEC §5.5.
pub fn verify_near(a: &CachedFile, b: &CachedFile, cfg: &ScanConfig) -> bool {
    if !aspect_ratio_matches(a, b, cfg.ratio_tol) {
        return false;
    }
    if hamming256(&a.dhash256, &b.dhash256) > cfg.max_dist256() {
        return false;
    }
    max_block_mean_difference(&a.gray256, &b.gray256) <= cfg.block_max
}

/// Mutable hash index used by GroupStore to detect mutations that cannot
/// possibly affect duplicate membership. Removed hashes remain as harmless
/// BK-tree nodes; active counts filter those stale entries from query results.
pub(crate) struct MutableCandidateIndex {
    tree: BKTree<u64, Hamming64>,
    phash_tree: BKTree<u64, Hamming64>,
    active_counts: BTreeMap<u64, usize>,
    active_phash_counts: BTreeMap<u64, usize>,
    max_dist: u32,
}

impl MutableCandidateIndex {
    pub(crate) fn new(max_dist: u32) -> Self {
        Self {
            tree: BKTree::new(Hamming64),
            phash_tree: BKTree::new(Hamming64),
            active_counts: BTreeMap::new(),
            active_phash_counts: BTreeMap::new(),
            max_dist,
        }
    }

    pub(crate) fn insert(&mut self, dhash: u64, phash: u64) {
        let count = self.active_counts.entry(dhash).or_insert(0);
        if *count == 0 {
            self.tree.add(dhash);
        }
        *count += 1;
        let count = self.active_phash_counts.entry(phash).or_insert(0);
        if *count == 0 {
            self.phash_tree.add(phash);
        }
        *count += 1;
    }

    pub(crate) fn remove(&mut self, dhash: u64, phash: u64) {
        if let Some(count) = self.active_counts.get_mut(&dhash) {
            *count -= 1;
            if *count == 0 {
                self.active_counts.remove(&dhash);
            }
        }
        if let Some(count) = self.active_phash_counts.get_mut(&phash) {
            *count -= 1;
            if *count == 0 {
                self.active_phash_counts.remove(&phash);
            }
        }
    }

    /// True if at least one currently active hash can be a dHash candidate.
    pub(crate) fn has_candidate(&self, dhash: u64, phash: u64) -> bool {
        if self.max_dist >= 64 {
            return !self.active_counts.is_empty() || !self.active_phash_counts.is_empty();
        }
        let dhash_match = self.tree.find(&dhash, self.max_dist).any(|(_, matched)| {
            self.active_counts
                .get(matched)
                .is_some_and(|count| *count > 0)
        });
        dhash_match
            || self
                .phash_tree
                .find(&phash, self.max_dist)
                .any(|(_, matched)| {
                    self.active_phash_counts
                        .get(matched)
                        .is_some_and(|count| *count > 0)
                })
    }
}

struct Hamming64;

impl Metric<u64> for Hamming64 {
    fn distance(&self, a: &u64, b: &u64) -> u32 {
        (a ^ b).count_ones()
    }

    fn threshold_distance(&self, a: &u64, b: &u64, threshold: u32) -> Option<u32> {
        let distance = self.distance(a, b);
        (distance <= threshold).then_some(distance)
    }
}

/// Indexes unique dHash64 values while retaining every file sharing each hash.
pub(crate) struct CandidateIndex {
    tree: BKTree<u64, Hamming64>,
    indices_by_hash: BTreeMap<u64, Vec<usize>>,
    phash_tree: BKTree<u64, Hamming64>,
    indices_by_phash: BTreeMap<u64, Vec<usize>>,
    all_indices: Vec<usize>,
}

impl CandidateIndex {
    pub(crate) fn new(files: &[CachedFile]) -> Self {
        let mut indices_by_hash: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
        let mut insertion_order = Vec::new();
        let mut indices_by_phash: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
        let mut phash_insertion_order = Vec::new();
        for (index, file) in files.iter().enumerate() {
            match indices_by_hash.entry(file.dhash64) {
                Entry::Vacant(entry) => {
                    insertion_order.push(file.dhash64);
                    entry.insert(vec![index]);
                }
                Entry::Occupied(mut entry) => entry.get_mut().push(index),
            }
            match indices_by_phash.entry(file.phash64) {
                Entry::Vacant(entry) => {
                    phash_insertion_order.push(file.phash64);
                    entry.insert(vec![index]);
                }
                Entry::Occupied(mut entry) => entry.get_mut().push(index),
            }
        }

        // Preserve first-seen file order instead of sorted hash order; this avoids
        // building a needlessly skewed tree when neighbouring hashes are sorted.
        let mut tree = BKTree::new(Hamming64);
        tree.extend(insertion_order);
        let mut phash_tree = BKTree::new(Hamming64);
        phash_tree.extend(phash_insertion_order);

        Self {
            tree,
            indices_by_hash,
            phash_tree,
            indices_by_phash,
            all_indices: (0..files.len()).collect(),
        }
    }

    /// Returns all file indices whose dHash64 lies within the Hamming radius.
    pub(crate) fn matching_indices(&self, dhash: u64, phash: u64, max_dist: u32) -> Vec<usize> {
        if max_dist >= 64 {
            return self.all_indices.clone();
        }

        let mut matches = Vec::new();
        for (_, matched_hash) in self.tree.find(&dhash, max_dist) {
            if let Some(indices) = self.indices_by_hash.get(matched_hash) {
                matches.extend(indices.iter().copied());
            }
        }
        for (_, matched_hash) in self.phash_tree.find(&phash, max_dist) {
            if let Some(indices) = self.indices_by_phash.get(matched_hash) {
                matches.extend(indices.iter().copied());
            }
        }
        matches.sort_unstable();
        matches.dedup();
        matches
    }
}

/// Returns every pair whose 64-bit dHash distance is at most max_dist.
///
/// Unique hashes are indexed in a BK-tree (adapted from Czkawka's MIT-licensed
/// implementation). File indices sharing a hash stay in a separate bucket so
/// identical hashes are not collapsed into a single file.
pub fn candidate_pairs(files: &[CachedFile], max_dist: u32) -> Vec<(usize, usize)> {
    if files.len() < 2 {
        return Vec::new();
    }
    if max_dist >= 64 {
        return (0..files.len())
            .flat_map(|left| ((left + 1)..files.len()).map(move |right| (left, right)))
            .collect();
    }

    let index = CandidateIndex::new(files);
    let mut pairs = Vec::new();
    for (hash, indices) in &index.indices_by_hash {
        for (_, matched_hash) in index.tree.find(hash, max_dist) {
            // Every distinct hash pair is emitted only from its lower key.
            if matched_hash < hash {
                continue;
            }
            let Some(matched_indices) = index.indices_by_hash.get(matched_hash) else {
                continue;
            };

            if matched_hash == hash {
                for (left_pos, &left) in indices.iter().enumerate() {
                    for &right in &indices[(left_pos + 1)..] {
                        pairs.push((left, right));
                    }
                }
            } else {
                for &left in indices {
                    for &right in matched_indices {
                        pairs.push(if left < right {
                            (left, right)
                        } else {
                            (right, left)
                        });
                    }
                }
            }
        }
    }

    pairs.sort_unstable();
    pairs
}

/// Counts the union of dHash64 and pHash64 candidate pairs without retaining
/// the full pair list. Each left-hand image stores only its current candidate
/// indices, which are sorted/deduplicated before counting.
pub fn count_candidate_pairs_from_fingerprints(
    dhashes: &[u64],
    phashes: &[u64],
    max_dist: u32,
) -> Option<u64> {
    if dhashes.len() != phashes.len() {
        return None;
    }
    if dhashes.len() < 2 {
        return Some(0);
    }

    fn make_index(hashes: &[u64]) -> (BKTree<u64, Hamming64>, BTreeMap<u64, Vec<usize>>) {
        let mut buckets: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
        let mut order = Vec::new();
        for (index, hash) in hashes.iter().copied().enumerate() {
            match buckets.entry(hash) {
                Entry::Vacant(entry) => {
                    order.push(hash);
                    entry.insert(vec![index]);
                }
                Entry::Occupied(mut entry) => entry.get_mut().push(index),
            }
        }
        let mut tree = BKTree::new(Hamming64);
        tree.extend(order);
        (tree, buckets)
    }

    if max_dist >= 64 {
        let n = dhashes.len() as u64;
        return Some(n.saturating_mul(n.saturating_sub(1)) / 2);
    }

    let (d_tree, d_buckets) = make_index(dhashes);
    let (p_tree, p_buckets) = make_index(phashes);
    let mut count = 0u64;

    for (left, (&dhash, &phash)) in dhashes.iter().zip(phashes).enumerate() {
        let mut candidates = Vec::new();
        for (_, hash) in d_tree.find(&dhash, max_dist) {
            if let Some(indices) = d_buckets.get(hash) {
                candidates.extend(indices.iter().copied());
            }
        }
        for (_, hash) in p_tree.find(&phash, max_dist) {
            if let Some(indices) = p_buckets.get(hash) {
                candidates.extend(indices.iter().copied());
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        count =
            count.saturating_add(candidates.iter().filter(|&&right| right > left).count() as u64);
    }
    Some(count)
}

/// Counts dHash64 candidate pairs without allocating the pair list.
///
/// This is used by the benchmark so a dense hash bucket cannot consume memory
/// proportional to the number of candidate pairs.
pub fn count_candidate_pairs_from_hashes(hashes: &[u64], max_dist: u32) -> u64 {
    if hashes.len() < 2 {
        return 0;
    }
    if max_dist >= 64 {
        let count = hashes.len() as u64;
        return count.saturating_mul(count.saturating_sub(1)) / 2;
    }

    let mut indices_by_hash: BTreeMap<u64, usize> = BTreeMap::new();
    let mut insertion_order = Vec::new();
    for hash in hashes.iter().copied() {
        match indices_by_hash.entry(hash) {
            Entry::Vacant(entry) => {
                insertion_order.push(hash);
                entry.insert(1);
            }
            Entry::Occupied(mut entry) => *entry.get_mut() += 1,
        }
    }

    let mut tree = BKTree::new(Hamming64);
    tree.extend(insertion_order);

    let mut count = 0u64;
    for (hash, &bucket_size) in &indices_by_hash {
        for (_, matched_hash) in tree.find(hash, max_dist) {
            if matched_hash < hash {
                continue;
            }
            let Some(&matched_size) = indices_by_hash.get(matched_hash) else {
                continue;
            };
            let pairs = if matched_hash == hash {
                let size = bucket_size as u64;
                size.saturating_mul(size.saturating_sub(1)) / 2
            } else {
                (bucket_size as u64).saturating_mul(matched_size as u64)
            };
            count = count.saturating_add(pairs);
        }
    }

    count
}

/// Generates all candidate pairs from a compact dHash64 array.
///
/// This variant is intended for benchmarks and callers that do not need to
/// materialize decoded grayscale images. It uses the same recall-safe BK-tree
/// search as `candidate_pairs`.
pub fn candidate_pairs_from_hashes(hashes: &[u64], max_dist: u32) -> Vec<(usize, usize)> {
    if hashes.len() < 2 {
        return Vec::new();
    }
    if max_dist >= 64 {
        return (0..hashes.len())
            .flat_map(|left| ((left + 1)..hashes.len()).map(move |right| (left, right)))
            .collect();
    }

    let mut indices_by_hash: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    let mut insertion_order = Vec::new();
    for (index, hash) in hashes.iter().copied().enumerate() {
        match indices_by_hash.entry(hash) {
            Entry::Vacant(entry) => {
                insertion_order.push(hash);
                entry.insert(vec![index]);
            }
            Entry::Occupied(mut entry) => entry.get_mut().push(index),
        }
    }

    let mut tree = BKTree::new(Hamming64);
    tree.extend(insertion_order);

    let mut pairs = Vec::new();
    for (hash, indices) in &indices_by_hash {
        for (_, matched_hash) in tree.find(hash, max_dist) {
            if matched_hash < hash {
                continue;
            }
            let Some(matched_indices) = indices_by_hash.get(matched_hash) else {
                continue;
            };

            if matched_hash == hash {
                for (left_pos, &left) in indices.iter().enumerate() {
                    for &right in &indices[(left_pos + 1)..] {
                        pairs.push((left, right));
                    }
                }
            } else {
                for &left in indices {
                    for &right in matched_indices {
                        pairs.push(if left < right {
                            (left, right)
                        } else {
                            (right, left)
                        });
                    }
                }
            }
        }
    }

    pairs.sort_unstable();
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutable_candidate_index_tracks_active_duplicate_hashes() {
        let mut index = MutableCandidateIndex::new(1);
        index.insert(0, 0);
        index.insert(0, 0);
        assert!(index.has_candidate(1, 1));

        index.remove(0, 0);
        assert!(index.has_candidate(1, 1));
        index.remove(0, 0);
        assert!(!index.has_candidate(1, 1));

        // Re-adding a previously removed hash reuses its BK-tree node.
        index.insert(0, 0);
        assert!(index.has_candidate(1, 1));
        index.insert(u64::MAX, u64::MAX);
        assert!(index.has_candidate(1, 1));
    }

    #[test]
    fn bk_tree_finds_pairs_with_distributed_bit_differences() {
        // The differing bits are deliberately distributed over the hash.
        let hashes = [
            0u64,
            1 | (1 << 9) | (1 << 18) | (1 << 27) | (1 << 36) | (1 << 45) | (1 << 54) | (1 << 63),
            u64::MAX,
        ];
        let files = hashes
            .into_iter()
            .enumerate()
            .map(|(index, hash)| {
                let mut file = test_file(index as u64);
                file.dhash64 = hash;
                file
            })
            .collect::<Vec<_>>();
        let pairs = candidate_pairs(&files, 10);
        assert!(pairs.contains(&(0, 1)));
        assert!(!pairs.contains(&(0, 2)));
    }

    #[test]
    fn candidate_index_recovers_pairs_from_phash_when_dhash64_misses() {
        let mut a = test_file(1);
        let mut b = test_file(2);
        a.dhash64 = 0;
        b.dhash64 = u64::MAX;
        a.phash64 = 0;
        b.phash64 = 1;
        let index = CandidateIndex::new(&[a, b]);
        assert_eq!(index.matching_indices(0, 0, 1), vec![0, 1]);
    }

    #[test]
    fn radius_zero_finds_identical_hashes() {
        let mut a = test_file(1);
        let mut b = test_file(2);
        a.dhash64 = 42;
        b.dhash64 = 42;
        assert_eq!(candidate_pairs(&[a, b], 0), vec![(0, 1)]);
    }

    #[test]
    fn identical_hash_bucket_keeps_all_files_and_emits_each_pair_once() {
        let files = (0..4)
            .map(|id| {
                let mut file = test_file(id);
                file.dhash64 = 77;
                file
            })
            .collect::<Vec<_>>();
        assert_eq!(
            candidate_pairs(&files, 0),
            vec![(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]
        );
    }

    #[test]
    fn ratio_comparison_uses_reference_as_denominator() {
        let a = test_file(1);
        let mut b = test_file(2);
        b.info.width = 200;
        b.info.height = 100;
        assert!(aspect_ratio_matches(&a, &b, 0.02));
        b.info.width = 205;
        assert!(!aspect_ratio_matches(&a, &b, 0.02));
    }

    #[test]
    fn bk_tree_has_no_false_negatives_against_brute_force() {
        // Deterministic pseudo-random data keeps this regression test reproducible.
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let hashes = (0..160)
            .map(|_| {
                state ^= state << 7;
                state ^= state >> 9;
                state ^= state << 8;
                state
            })
            .collect::<Vec<_>>();
        let files = hashes
            .iter()
            .enumerate()
            .map(|(index, hash)| {
                let mut file = test_file(index as u64);
                file.dhash64 = *hash;
                file
            })
            .collect::<Vec<_>>();

        for radius in [0, 1, 2, 5, 10, 20] {
            let actual = candidate_pairs(&files, radius)
                .into_iter()
                .collect::<std::collections::HashSet<_>>();
            for left in 0..files.len() {
                for right in (left + 1)..files.len() {
                    let distance = (files[left].dhash64 ^ files[right].dhash64).count_ones();
                    if distance <= radius {
                        assert!(
                            actual.contains(&(left, right)),
                            "missed pair ({left}, {right}) at radius {radius}"
                        );
                    } else {
                        assert!(
                            !actual.contains(&(left, right)),
                            "returned out-of-radius pair ({left}, {right}) at radius {radius}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn compact_hash_candidate_search_matches_brute_force() {
        let hashes = [0u64, 1, 1, 0b1011, 0x8000_0000_0000_0000, u64::MAX];

        for radius in [0, 1, 2, 4, 10, 63, 64] {
            let actual = candidate_pairs_from_hashes(&hashes, radius)
                .into_iter()
                .collect::<std::collections::HashSet<_>>();
            let expected = (0..hashes.len())
                .flat_map(|left| ((left + 1)..hashes.len()).map(move |right| (left, right)))
                .filter(|(left, right)| (hashes[*left] ^ hashes[*right]).count_ones() <= radius)
                .collect::<std::collections::HashSet<_>>();
            assert_eq!(actual, expected, "radius {radius}");
        }
    }

    #[test]
    fn multihash_candidate_count_matches_brute_force_union() {
        let dhashes = [0u64, 1, u64::MAX, 0, 0x8000_0000_0000_0000, 7];
        let phashes = [u64::MAX, 0, u64::MAX, 1, 0, 6];
        for radius in [0, 1, 2, 5, 10, 63, 64] {
            let expected = (0..dhashes.len())
                .flat_map(|left| ((left + 1)..dhashes.len()).map(move |right| (left, right)))
                .filter(|(left, right)| {
                    (dhashes[*left] ^ dhashes[*right]).count_ones() <= radius
                        || (phashes[*left] ^ phashes[*right]).count_ones() <= radius
                })
                .count() as u64;
            assert_eq!(
                count_candidate_pairs_from_fingerprints(&dhashes, &phashes, radius),
                Some(expected),
                "radius {radius}"
            );
        }
        assert_eq!(
            count_candidate_pairs_from_fingerprints(&[1, 2], &[1], 1),
            None
        );
    }

    #[test]
    fn compact_hash_candidate_count_matches_materialized_pairs() {
        let hashes = [0u64, 1, 1, 0b1011, u64::MAX];
        for radius in [0, 1, 2, 4, 10, 63, 64] {
            assert_eq!(
                count_candidate_pairs_from_hashes(&hashes, radius) as usize,
                candidate_pairs_from_hashes(&hashes, radius).len(),
                "radius {radius}"
            );
        }
    }

    #[test]
    fn compact_hash_count_handles_dense_buckets_without_pair_storage() {
        let hashes = vec![0u64; 40_000];
        assert_eq!(count_candidate_pairs_from_hashes(&hashes, 0), 799_980_000);
    }

    #[test]
    fn radius_at_least_hash_width_returns_every_pair() {
        let files = (0..4).map(test_file).collect::<Vec<_>>();
        assert_eq!(
            candidate_pairs(&files, 64),
            vec![(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]
        );
    }

    fn test_file(id: u64) -> CachedFile {
        use crate::types::{FileId, FileInfo};
        use std::path::PathBuf;
        use std::time::{Duration, UNIX_EPOCH};
        CachedFile {
            info: FileInfo {
                id: FileId(id),
                path: PathBuf::from(format!("{id}.png")),
                size: 100,
                mtime: UNIX_EPOCH + Duration::from_secs(id),
                width: 200,
                height: 100,
                has_exif: false,
                ext: "png".into(),
            },
            dhash64: 0,
            phash64: 0,
            dhash256: [0; 32],
            gray256: Box::new([127; 256 * 256]),
            full_hash: None,
        }
    }
}
