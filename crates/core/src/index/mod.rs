//! Stage 3 candidate retrieval over fixed-width binary fingerprints.
//!
//! Every perceptual hash gets its **own** index and radius; results of several
//! indexes are fused as a union of canonical `(min, max)` pairs. Three
//! interchangeable structures implement [`HashIndex`]:
//!
//! | Structure | Best for |
//! |---|---|
//! | [`LinearIndex`] | tiny collections; also the correctness oracle in tests |
//! | [`BkTreeIndex`] | 64-bit hashes at small radius |
//! | [`MihIndex`] | 256-bit hashes and large collections (multi-index hashing) |

mod bk;
mod linear;
mod mih;

pub use bk::BkTreeIndex;
pub use linear::LinearIndex;
pub use mih::MihIndex;

/// Compact identifier of an image inside one scan (dense, caller assigned).
pub type ImageId = u32;

/// Fingerprint families that get their own index and threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HashKind {
    DHash64,
    /// Experimental DCT hash from PR #36; only used by the benchmark harness.
    PHash64,
    Pdq256,
}

impl HashKind {
    pub const fn bits(self) -> usize {
        match self {
            HashKind::DHash64 | HashKind::PHash64 => 64,
            HashKind::Pdq256 => 256,
        }
    }

    pub const fn bytes(self) -> usize {
        self.bits() / 8
    }

    pub const fn name(self) -> &'static str {
        match self {
            HashKind::DHash64 => "dhash64",
            HashKind::PHash64 => "phash64",
            HashKind::Pdq256 => "pdq256",
        }
    }
}

/// A searchable set of fingerprints of one [`HashKind`].
pub trait HashIndex: Send + Sync {
    fn kind(&self) -> HashKind;

    /// Adds `id` with the given fingerprint (`kind().bytes()` bytes).
    ///
    /// The id must not already be present; to change a fingerprint call
    /// [`HashIndex::remove`] first.
    fn insert(&mut self, id: ImageId, bits: &[u8]);

    /// Removes `id`; `bits` must be the fingerprint it was inserted with.
    /// Returns whether the id was present.
    fn remove(&mut self, id: ImageId, bits: &[u8]) -> bool;

    /// Every stored id whose fingerprint is within `max_dist` bits of `bits`,
    /// with its exact distance, sorted by id. May include the query's own id.
    fn query_within(&self, bits: &[u8], max_dist: u32) -> Vec<(ImageId, u32)>;

    /// Number of live entries.
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Packs a fingerprint into little-endian 64-bit words.
///
/// # Panics
/// Panics when the length is not a multiple of 8 bytes.
pub(crate) fn to_words(bits: &[u8]) -> Vec<u64> {
    assert!(
        bits.len().is_multiple_of(8) && !bits.is_empty(),
        "fingerprints must be a non-zero multiple of 8 bytes"
    );
    bits.as_chunks::<8>()
        .0
        .iter()
        .map(|chunk| u64::from_le_bytes(*chunk))
        .collect()
}

#[inline]
pub(crate) fn hamming_words(a: &[u64], b: &[u64]) -> u32 {
    a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum()
}

/// Union of candidate pairs from any number of retrieval passes.
///
/// Pairs are canonicalized to `(min, max)`, self pairs are dropped and the
/// result is sorted and deduplicated, so the outcome never depends on which
/// index produced a pair or in which order the indexes ran.
pub fn fuse_pairs<I>(pairs: I) -> Vec<(ImageId, ImageId)>
where
    I: IntoIterator<Item = (ImageId, ImageId)>,
{
    let mut fused: Vec<(ImageId, ImageId)> = pairs
        .into_iter()
        .filter(|(a, b)| a != b)
        .map(|(a, b)| if a < b { (a, b) } else { (b, a) })
        .collect();
    fused.sort_unstable();
    fused.dedup();
    fused
}

/// All pairs of items whose fingerprints are within `max_dist` of each other,
/// found by querying `index` once per item.
pub fn self_join<'a>(
    index: &dyn HashIndex,
    items: impl IntoIterator<Item = (ImageId, &'a [u8])>,
    max_dist: u32,
) -> Vec<(ImageId, ImageId)> {
    let mut pairs = Vec::new();
    for (id, bits) in items {
        for (other, _) in index.query_within(bits, max_dist) {
            if other != id {
                pairs.push((id, other));
            }
        }
    }
    fuse_pairs(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuse_pairs_canonicalizes_and_deduplicates() {
        let fused = fuse_pairs([(3, 1), (1, 3), (2, 2), (1, 2), (2, 1)]);
        assert_eq!(fused, vec![(1, 2), (1, 3)]);
    }

    #[test]
    fn words_round_trip_distance() {
        let a = [0xFFu8; 32];
        let b = [0u8; 32];
        assert_eq!(hamming_words(&to_words(&a), &to_words(&b)), 256);
        assert_eq!(hamming_words(&to_words(&a), &to_words(&a)), 0);
    }
}

#[cfg(test)]
mod equivalence_tests {
    use super::*;

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 11
        }

        fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| (self.next() & 0xFF) as u8).collect()
        }
    }

    fn flip(bits: &[u8], count: usize, rng: &mut Lcg) -> Vec<u8> {
        let mut out = bits.to_vec();
        let total = out.len() * 8;
        let mut chosen = std::collections::BTreeSet::new();
        while chosen.len() < count {
            chosen.insert((rng.next() as usize) % total);
        }
        for bit in chosen {
            out[bit / 8] ^= 1 << (bit % 8);
        }
        out
    }

    fn corpus(kind: HashKind, clusters: usize, rng: &mut Lcg) -> Vec<Vec<u8>> {
        let mut all = Vec::new();
        for _ in 0..clusters {
            let base = rng.bytes(kind.bytes());
            all.push(base.clone());
            for _ in 0..3 {
                let flips = (rng.next() % 36) as usize;
                all.push(flip(&base, flips, rng));
            }
        }
        all
    }

    fn assert_same_results(kind: HashKind, radii: &[u32], chunks: usize) {
        let mut rng = Lcg(0xD00D);
        let hashes = corpus(kind, 60, &mut rng);
        let mut linear = LinearIndex::new(kind);
        let mut bk = BkTreeIndex::new(kind);
        let mut mih = MihIndex::new(kind, chunks);
        for (id, bits) in hashes.iter().enumerate() {
            linear.insert(id as ImageId, bits);
            bk.insert(id as ImageId, bits);
            mih.insert(id as ImageId, bits);
        }
        for radius in radii {
            for bits in &hashes {
                let expected = linear.query_within(bits, *radius);
                assert_eq!(bk.query_within(bits, *radius), expected, "bk r={radius}");
                assert_eq!(mih.query_within(bits, *radius), expected, "mih r={radius}");
            }
        }
    }

    #[test]
    fn all_indexes_agree_on_pdq_hashes() {
        assert_same_results(HashKind::Pdq256, &[0, 1, 17, 31, 32, 40, 64, 100], 16);
        assert_same_results(HashKind::Pdq256, &[0, 5, 31, 32], 20);
    }

    #[test]
    fn all_indexes_agree_on_64_bit_hashes() {
        assert_same_results(HashKind::DHash64, &[0, 1, 4, 10, 16, 20, 63, 64], 4);
        assert_same_results(HashKind::DHash64, &[0, 3, 10], 6);
    }

    #[test]
    fn removal_and_reinsertion_keep_indexes_consistent() {
        let kind = HashKind::Pdq256;
        let mut rng = Lcg(5);
        let hashes = corpus(kind, 20, &mut rng);
        let mut linear = LinearIndex::new(kind);
        let mut bk = BkTreeIndex::new(kind);
        let mut mih = MihIndex::new(kind, 16);
        for (id, bits) in hashes.iter().enumerate() {
            linear.insert(id as ImageId, bits);
            bk.insert(id as ImageId, bits);
            mih.insert(id as ImageId, bits);
        }
        for id in (0..hashes.len()).step_by(3) {
            assert!(linear.remove(id as ImageId, &hashes[id]));
            assert!(bk.remove(id as ImageId, &hashes[id]));
            assert!(mih.remove(id as ImageId, &hashes[id]));
        }
        assert!(!mih.remove(0, &hashes[0]));
        // Re-insert one removed id with a different fingerprint.
        let replacement = rng.bytes(kind.bytes());
        linear.insert(0, &replacement);
        bk.insert(0, &replacement);
        mih.insert(0, &replacement);
        assert_eq!(linear.len(), mih.len());
        assert_eq!(linear.len(), bk.len());
        for bits in hashes.iter().chain(std::iter::once(&replacement)) {
            let expected = linear.query_within(bits, 32);
            assert_eq!(bk.query_within(bits, 32), expected);
            assert_eq!(mih.query_within(bits, 32), expected);
        }
    }

    #[test]
    fn recommended_chunks_follow_log2_of_collection_size() {
        assert_eq!(MihIndex::recommended_chunks(HashKind::Pdq256, 100_000), 16);
        assert_eq!(MihIndex::recommended_chunks(HashKind::Pdq256, 1_000), 26);
        assert_eq!(MihIndex::recommended_chunks(HashKind::DHash64, 100_000), 4);
    }
}
