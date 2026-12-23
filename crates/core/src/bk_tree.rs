// Adapted from qarmin/czkawka's BK-tree implementation:
// https://github.com/qarmin/czkawka/blob/3040774f2bdc91805dfa161510ed1ffefe870327/czkawka_core/src/common/bk_tree/mod.rs
// Czkawka is MIT-licensed (Copyright (c) 2020-2026 Rafał Mikrut).
// Its implementation is based on bk-tree 0.5.0 by Eugene Bulkin (MIT).
// See docs/THIRD_PARTY_NOTICES.md for the required license notices.

use std::borrow::Borrow;

/// A metric distance function. Implementations must satisfy:
/// - distance(a, b) == 0 if and only if a == b;
/// - distance(a, b) == distance(b, a);
/// - distance(a, c) <= distance(a, b) + distance(b, c).
///
/// BK-tree pruning is not correct for distances that violate these axioms.
pub trait Metric<K: ?Sized> {
    fn distance(&self, a: &K, b: &K) -> u32;

    /// Returns Some(distance) only when distance is at most threshold.
    fn threshold_distance(&self, a: &K, b: &K, threshold: u32) -> Option<u32>;
}

struct Node<K> {
    key: K,
    /// Child edges are sorted by distance from this node.
    children: Vec<(u32, usize)>,
}

impl<K> Node<K> {
    fn max_child_distance(&self) -> u32 {
        self.children.last().map_or(0, |(distance, _)| *distance)
    }
}

/// A BK-tree stored in a contiguous node arena.
pub struct BKTree<K, M> {
    nodes: Vec<Node<K>>,
    metric: M,
}

impl<K, M: Metric<K>> BKTree<K, M> {
    pub fn new(metric: M) -> Self {
        Self {
            nodes: Vec::new(),
            metric,
        }
    }

    /// Adds a key. Equal keys are represented once in the tree.
    pub fn add(&mut self, key: K) {
        let Some(root) = self.nodes.first() else {
            self.nodes.push(Node {
                key,
                children: Vec::new(),
            });
            return;
        };

        let mut current_index = 0usize;
        let mut current_distance = self.metric.distance(&root.key, &key);
        while current_distance > 0 {
            let Some(current) = self.nodes.get(current_index) else {
                return;
            };
            match current
                .children
                .binary_search_by_key(&current_distance, |(distance, _)| *distance)
            {
                Ok(position) => {
                    current_index = current.children[position].1;
                    let Some(next) = self.nodes.get(current_index) else {
                        return;
                    };
                    current_distance = self.metric.distance(&next.key, &key);
                }
                Err(position) => {
                    let new_index = self.nodes.len();
                    self.nodes.push(Node {
                        key,
                        children: Vec::new(),
                    });
                    if let Some(parent) = self.nodes.get_mut(current_index) {
                        parent
                            .children
                            .insert(position, (current_distance, new_index));
                    }
                    return;
                }
            }
        }
    }

    /// Finds all keys within tolerance, returning (distance, key) pairs.
    pub fn find<'a, 'q, Q: ?Sized>(&'a self, key: &'q Q, tolerance: u32) -> Find<'a, 'q, K, Q, M>
    where
        K: Borrow<Q>,
        M: Metric<Q>,
    {
        Find {
            nodes: &self.nodes,
            candidates: if self.nodes.is_empty() {
                Vec::new()
            } else {
                vec![0]
            },
            tolerance,
            metric: &self.metric,
            key,
        }
    }
}

impl<K, M: Metric<K>> Extend<K> for BKTree<K, M> {
    fn extend<I: IntoIterator<Item = K>>(&mut self, keys: I) {
        for key in keys {
            self.add(key);
        }
    }
}

pub struct Find<'a, 'q, K, Q: ?Sized, M> {
    nodes: &'a [Node<K>],
    candidates: Vec<usize>,
    tolerance: u32,
    metric: &'a M,
    key: &'q Q,
}

impl<'a, K, Q: ?Sized, M> Iterator for Find<'a, '_, K, Q, M>
where
    K: Borrow<Q>,
    M: Metric<Q>,
{
    type Item = (u32, &'a K);

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(candidate) = self.candidates.pop() {
            let Some(current) = self.nodes.get(candidate) else {
                continue;
            };
            let cutoff = current.max_child_distance().saturating_add(self.tolerance);
            let Some(distance) =
                self.metric
                    .threshold_distance(self.key, current.key.borrow(), cutoff)
            else {
                continue;
            };

            let min_distance = distance.saturating_sub(self.tolerance);
            let max_distance = distance.saturating_add(self.tolerance);
            let first = current
                .children
                .partition_point(|(edge_distance, _)| *edge_distance < min_distance);
            let last = current
                .children
                .partition_point(|(edge_distance, _)| *edge_distance <= max_distance);
            if let Some(children) = current.children.get(first..last) {
                self.candidates
                    .extend(children.iter().map(|(_, index)| *index));
            }
            if distance <= self.tolerance {
                return Some((distance, &current.key));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hamming;

    impl Metric<u64> for Hamming {
        fn distance(&self, a: &u64, b: &u64) -> u32 {
            (a ^ b).count_ones()
        }

        fn threshold_distance(&self, a: &u64, b: &u64, threshold: u32) -> Option<u32> {
            let distance = self.distance(a, b);
            (distance <= threshold).then_some(distance)
        }
    }

    #[test]
    fn finds_all_keys_inside_hamming_radius() {
        let keys = [0u64, 1, 3, 7, 0xff, u64::MAX];
        let mut tree = BKTree::new(Hamming);
        tree.extend(keys);

        for query in keys {
            let actual = tree
                .find(&query, 2)
                .map(|(distance, key)| (*key, distance))
                .collect::<std::collections::HashMap<_, _>>();
            for candidate in keys {
                let distance = (query ^ candidate).count_ones();
                assert_eq!(actual.contains_key(&candidate), distance <= 2);
            }
        }
    }
}
