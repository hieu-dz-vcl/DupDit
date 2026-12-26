use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use super::{HashIndex, HashKind, ImageId, hamming_words, to_words};

/// Probe radii whose masks are cached at construction time.
const PRECOMPUTED_RADIUS: u32 = 3;

/// Multi-Index Hashing (Norouzi, Punjani & Fleet, 2012).
///
/// A `B`-bit fingerprint is split into `m` disjoint substrings, each stored in
/// its own hash table. If two fingerprints differ in at most `r = m·q + a`
/// bits (`a < m`), the pigeonhole principle guarantees that some substring `i`
/// differs in at most `q` bits (for `i <= a`) or in at most `q - 1` bits (for
/// `i > a`). A query therefore probes every table with a small Hamming ball
/// and verifies the union of hits against the full fingerprint, so the result
/// is exact while the number of verified candidates stays small.
pub struct MihIndex {
    kind: HashKind,
    /// `(first bit, width)` of each substring.
    chunks: Vec<(usize, usize)>,
    tables: Vec<HashMap<u32, Vec<u32>, BuildHasherDefault<FastHasher>>>,
    /// Probe masks (all bit patterns up to a radius) per `(width, radius)`.
    masks: HashMap<(usize, u32), Vec<u32>>,
    words_per_hash: usize,
    /// Per slot data; slots are never reused so bucket entries stay valid.
    slot_ids: Vec<ImageId>,
    slot_words: Vec<u64>,
    slot_live: Vec<bool>,
    id_to_slot: HashMap<ImageId, u32>,
    live: usize,
}

#[derive(Default)]
struct FastHasher(u64);

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn write_u32(&mut self, value: u32) {
        self.0 = u64::from(value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 29;
    }
}

impl MihIndex {
    /// Creates an index with `chunks` substrings (`>= 2`; widths of at most 24 bits).
    pub fn new(kind: HashKind, chunks: usize) -> Self {
        let bits = kind.bits();
        assert!(chunks >= 2 && chunks <= bits, "invalid substring count");
        let (base, extra) = (bits / chunks, bits % chunks);
        assert!(base < 24, "substrings wider than 24 bits are impractical");
        let mut layout = Vec::with_capacity(chunks);
        let mut start = 0;
        for index in 0..chunks {
            let width = base + usize::from(index < extra);
            layout.push((start, width));
            start += width;
        }
        let mut masks = HashMap::new();
        for (_, width) in &layout {
            for radius in 0..=PRECOMPUTED_RADIUS {
                masks
                    .entry((*width, radius))
                    .or_insert_with(|| enumerate_masks(*width, radius));
            }
        }
        Self {
            kind,
            tables: (0..chunks).map(|_| HashMap::default()).collect(),
            chunks: layout,
            masks,
            words_per_hash: kind.bytes() / 8,
            slot_ids: Vec::new(),
            slot_words: Vec::new(),
            slot_live: Vec::new(),
            id_to_slot: HashMap::new(),
            live: 0,
        }
    }

    /// Substring count that puts each substring near `log2(n)` bits (the
    /// optimum from the MIH paper), clamped to a practical 8..=16 bit width.
    pub fn recommended_chunks(kind: HashKind, expected_items: usize) -> usize {
        let log2 = (expected_items.max(2) as f64).log2().round() as usize;
        let width = log2.clamp(8, 16);
        kind.bits().div_ceil(width).max(2)
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    fn chunk_value(words: &[u64], start: usize, width: usize) -> u32 {
        let mut value = 0u64;
        for offset in 0..width {
            let bit = start + offset;
            value |= ((words[bit / 64] >> (bit % 64)) & 1) << offset;
        }
        value as u32
    }
}

impl HashIndex for MihIndex {
    fn kind(&self) -> HashKind {
        self.kind
    }

    fn insert(&mut self, id: ImageId, bits: &[u8]) {
        assert_eq!(bits.len(), self.kind.bytes(), "wrong fingerprint width");
        let words = to_words(bits);
        let slot = u32::try_from(self.slot_ids.len()).expect("fewer than 2^32 insertions");
        for (table, (start, width)) in self.tables.iter_mut().zip(&self.chunks) {
            table
                .entry(Self::chunk_value(&words, *start, *width))
                .or_default()
                .push(slot);
        }
        self.slot_ids.push(id);
        self.slot_words.extend_from_slice(&words);
        self.slot_live.push(true);
        self.id_to_slot.insert(id, slot);
        self.live += 1;
    }

    fn remove(&mut self, id: ImageId, _bits: &[u8]) -> bool {
        let Some(slot) = self.id_to_slot.remove(&id) else {
            return false;
        };
        self.slot_live[slot as usize] = false;
        self.live -= 1;
        true
    }

    fn query_within(&self, bits: &[u8], max_dist: u32) -> Vec<(ImageId, u32)> {
        let query = to_words(bits);
        let chunks = self.chunks.len() as u32;
        let (quotient, remainder) = (max_dist / chunks, max_dist % chunks);

        let mut slots: Vec<u32> = Vec::new();
        for (index, (table, (start, width))) in self.tables.iter().zip(&self.chunks).enumerate() {
            let radius = if (index as u32) <= remainder {
                quotient
            } else if quotient == 0 {
                continue;
            } else {
                quotient - 1
            };
            let value = Self::chunk_value(&query, *start, *width);
            let computed;
            let masks = match self.masks.get(&(*width, radius)) {
                Some(cached) => cached,
                None => {
                    computed = enumerate_masks(*width, radius);
                    &computed
                }
            };
            for mask in masks {
                if let Some(bucket) = table.get(&(value ^ mask)) {
                    slots.extend_from_slice(bucket);
                }
            }
        }
        slots.sort_unstable();
        slots.dedup();

        let mut found = Vec::new();
        for slot in slots {
            let slot = slot as usize;
            if !self.slot_live[slot] {
                continue;
            }
            let words =
                &self.slot_words[slot * self.words_per_hash..(slot + 1) * self.words_per_hash];
            let distance = hamming_words(&query, words);
            if distance <= max_dist {
                found.push((self.slot_ids[slot], distance));
            }
        }
        found.sort_unstable();
        found
    }

    fn len(&self) -> usize {
        self.live
    }
}

fn enumerate_masks(width: usize, radius: u32) -> Vec<u32> {
    let mut masks = vec![0u32];
    let mut frontier = vec![(0u32, 0usize)];
    for _ in 0..radius {
        let mut next = Vec::new();
        for (mask, first_free) in &frontier {
            for bit in *first_free..width {
                let flipped = mask | (1 << bit);
                masks.push(flipped);
                next.push((flipped, bit + 1));
            }
        }
        frontier = next;
    }
    masks
}
