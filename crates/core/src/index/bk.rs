use std::collections::HashMap;

use crate::bk_tree::{BKTree, Metric};

use super::{HashIndex, HashKind, ImageId, hamming_words, to_words};

struct HammingWords;

impl Metric<Box<[u64]>> for HammingWords {
    fn distance(&self, a: &Box<[u64]>, b: &Box<[u64]>) -> u32 {
        hamming_words(a, b)
    }

    fn threshold_distance(&self, a: &Box<[u64]>, b: &Box<[u64]>, threshold: u32) -> Option<u32> {
        let distance = hamming_words(a, b);
        (distance <= threshold).then_some(distance)
    }
}

impl Metric<[u64]> for HammingWords {
    fn distance(&self, a: &[u64], b: &[u64]) -> u32 {
        hamming_words(a, b)
    }

    fn threshold_distance(&self, a: &[u64], b: &[u64], threshold: u32) -> Option<u32> {
        let distance = hamming_words(a, b);
        (distance <= threshold).then_some(distance)
    }
}

/// BK-tree over unique fingerprints; ids sharing a fingerprint live in a bucket.
///
/// Removed fingerprints stay in the tree as harmless nodes whose bucket is
/// empty (same approach as the production candidate index).
pub struct BkTreeIndex {
    kind: HashKind,
    tree: BKTree<Box<[u64]>, HammingWords>,
    buckets: HashMap<Box<[u64]>, Vec<ImageId>>,
    live: usize,
}

impl BkTreeIndex {
    pub fn new(kind: HashKind) -> Self {
        Self {
            kind,
            tree: BKTree::new(HammingWords),
            buckets: HashMap::new(),
            live: 0,
        }
    }
}

impl HashIndex for BkTreeIndex {
    fn kind(&self) -> HashKind {
        self.kind
    }

    fn insert(&mut self, id: ImageId, bits: &[u8]) {
        assert_eq!(bits.len(), self.kind.bytes(), "wrong fingerprint width");
        let key: Box<[u64]> = to_words(bits).into_boxed_slice();
        // A repeated insert of the same (id, fingerprint) pair is a no-op.
        if let Some(bucket) = self.buckets.get_mut(&key) {
            if bucket.contains(&id) {
                return;
            }
            bucket.push(id);
        } else {
            self.tree.add(key.clone());
            self.buckets.insert(key, vec![id]);
        }
        self.live += 1;
    }

    fn remove(&mut self, id: ImageId, bits: &[u8]) -> bool {
        let key: Box<[u64]> = to_words(bits).into_boxed_slice();
        let Some(bucket) = self.buckets.get_mut(&key) else {
            return false;
        };
        let Some(position) = bucket.iter().position(|existing| *existing == id) else {
            return false;
        };
        bucket.swap_remove(position);
        self.live -= 1;
        true
    }

    fn query_within(&self, bits: &[u8], max_dist: u32) -> Vec<(ImageId, u32)> {
        let query = to_words(bits);
        let mut found = Vec::new();
        for (distance, key) in self.tree.find(query.as_slice(), max_dist) {
            if let Some(bucket) = self.buckets.get(key) {
                found.extend(bucket.iter().map(|id| (*id, distance)));
            }
        }
        found.sort_unstable();
        found
    }

    fn len(&self) -> usize {
        self.live
    }
}
