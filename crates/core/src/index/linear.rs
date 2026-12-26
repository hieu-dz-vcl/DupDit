use super::{HashIndex, HashKind, ImageId, hamming_words, to_words};

/// Brute-force scan over a flat word array. Exact, simple and the reference
/// implementation every other index is tested against.
pub struct LinearIndex {
    kind: HashKind,
    words_per_hash: usize,
    ids: Vec<ImageId>,
    words: Vec<u64>,
}

impl LinearIndex {
    pub fn new(kind: HashKind) -> Self {
        Self {
            kind,
            words_per_hash: kind.bytes() / 8,
            ids: Vec::new(),
            words: Vec::new(),
        }
    }
}

impl HashIndex for LinearIndex {
    fn kind(&self) -> HashKind {
        self.kind
    }

    fn insert(&mut self, id: ImageId, bits: &[u8]) {
        assert_eq!(bits.len(), self.kind.bytes(), "wrong fingerprint width");
        self.ids.push(id);
        self.words.extend(to_words(bits));
    }

    fn remove(&mut self, id: ImageId, _bits: &[u8]) -> bool {
        let Some(position) = self.ids.iter().position(|existing| *existing == id) else {
            return false;
        };
        self.ids.swap_remove(position);
        let start = position * self.words_per_hash;
        let tail = self.words.len() - self.words_per_hash;
        for offset in 0..self.words_per_hash {
            self.words.swap(start + offset, tail + offset);
        }
        self.words.truncate(tail);
        true
    }

    fn query_within(&self, bits: &[u8], max_dist: u32) -> Vec<(ImageId, u32)> {
        let query = to_words(bits);
        let mut found: Vec<(ImageId, u32)> = self
            .ids
            .iter()
            .zip(self.words.chunks_exact(self.words_per_hash))
            .filter_map(|(id, words)| {
                let distance = hamming_words(&query, words);
                (distance <= max_dist).then_some((*id, distance))
            })
            .collect();
        found.sort_unstable();
        found
    }

    fn len(&self) -> usize {
        self.ids.len()
    }
}
