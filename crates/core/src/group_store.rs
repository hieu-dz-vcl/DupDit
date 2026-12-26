//! Stateful storage for scan results and deterministic duplicate groups.
//!
//! The public API accepts files as they arrive and supports replacing/removing
//! cached records. A persistent candidate index detects mutations that cannot
//! affect existing groups; potentially relevant mutations still use the
//! canonical batch builder so reference ranking and split rules stay identical.
use std::collections::{BTreeMap, HashSet, btree_map::Entry};

use crate::cache::CachedFile;
use crate::config::ScanConfig;
use crate::group::build_groups;
use crate::matcher::MutableCandidateIndex;
use crate::types::{FileId, Group};

/// Owns the current scan snapshot and its derived duplicate groups.
pub struct GroupStore {
    config: ScanConfig,
    files: BTreeMap<FileId, CachedFile>,
    groups: Vec<Group>,
    group_members: HashSet<FileId>,
    candidate_index: MutableCandidateIndex,
    exact_counts: BTreeMap<(u64, [u8; 32]), usize>,
}

impl GroupStore {
    /// Creates an empty store using the scan's matching and ranking settings.
    pub fn new(config: ScanConfig) -> Self {
        let max_dist = config.max_dist;
        Self {
            config,
            files: BTreeMap::new(),
            groups: Vec::new(),
            group_members: HashSet::new(),
            candidate_index: MutableCandidateIndex::new(max_dist),
            exact_counts: BTreeMap::new(),
        }
    }

    /// Inserts a newly scanned file or replaces the record with the same ID.
    ///
    /// Returns the current groups. The returned slice is valid until the next
    /// mutation of this store.
    pub fn upsert(&mut self, file: CachedFile) -> &[Group] {
        self.upsert_many(std::iter::once(file));
        &self.groups
    }

    /// Inserts or replaces several files, rebuilding at most once when needed.
    ///
    /// Unrelated files update the candidate indexes without rebuilding groups.
    /// This is the preferred ingestion path for batches of decoded files.
    pub fn upsert_many<I>(&mut self, files: I) -> &[Group]
    where
        I: IntoIterator<Item = CachedFile>,
    {
        let mut changed = false;
        let mut affects_groups = false;
        for file in files {
            let id = file.info.id;
            if let Some(previous) = self.files.remove(&id) {
                affects_groups |= self.group_contains(id);
                self.remove_from_indexes(&previous);
            }

            affects_groups |= self.may_match_existing(&file);
            self.add_to_indexes(&file);
            self.files.insert(id, file);
            changed = true;
        }
        if changed && affects_groups {
            self.rebuild();
        }
        &self.groups
    }

    /// Removes a file from the scan snapshot.
    ///
    /// Returns true if the ID existed. Groups are recomputed only if the file
    /// belonged to a current duplicate group.
    pub fn remove(&mut self, id: FileId) -> bool {
        let Some(file) = self.files.remove(&id) else {
            return false;
        };
        let affects_groups = self.group_contains(id);
        self.remove_from_indexes(&file);
        if affects_groups {
            self.rebuild();
        }
        true
    }

    /// Removes several files and rebuilds groups once if anything changed.
    ///
    /// Returns the number of IDs that were present in the store.
    pub fn remove_many<I>(&mut self, ids: I) -> usize
    where
        I: IntoIterator<Item = FileId>,
    {
        let mut removed = 0;
        let mut affects_groups = false;
        for id in ids {
            if let Some(file) = self.files.remove(&id) {
                removed += 1;
                affects_groups |= self.group_contains(id);
                self.remove_from_indexes(&file);
            }
        }
        if affects_groups {
            self.rebuild();
        }
        removed
    }

    /// Returns the currently derived groups in deterministic quality order.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Number of files currently held by the store.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether the store currently contains no files.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Estimates bytes reclaimable by keeping the reference (first member) of
    /// each duplicate group and removing every other member.
    ///
    /// Missing file records are ignored defensively; normal GroupStore
    /// invariants ensure every group member has a corresponding file record.
    pub fn reclaimable_bytes(&self) -> u64 {
        self.groups
            .iter()
            .flat_map(|group| group.members.iter().skip(1))
            .filter_map(|member| self.files.get(&member.file))
            .fold(0_u64, |total, file| total.saturating_add(file.info.size))
    }

    fn group_contains(&self, id: FileId) -> bool {
        self.group_members.contains(&id)
    }

    fn may_match_existing(&self, file: &CachedFile) -> bool {
        if self
            .candidate_index
            .has_candidate(file.dhash64, file.phash64)
        {
            return true;
        }
        file.full_hash.is_some_and(|hash| {
            self.exact_counts
                .get(&(file.info.size, hash))
                .is_some_and(|count| *count > 0)
        })
    }

    fn add_to_indexes(&mut self, file: &CachedFile) {
        self.candidate_index.insert(file.dhash64, file.phash64);
        if let Some(hash) = file.full_hash {
            *self.exact_counts.entry((file.info.size, hash)).or_insert(0) += 1;
        }
    }

    fn remove_from_indexes(&mut self, file: &CachedFile) {
        self.candidate_index.remove(file.dhash64, file.phash64);
        if let Some(hash) = file.full_hash {
            let key = (file.info.size, hash);
            if let Entry::Occupied(mut entry) = self.exact_counts.entry(key) {
                let count = entry.get_mut();
                *count -= 1;
                if *count == 0 {
                    entry.remove();
                }
            }
        }
    }

    fn rebuild(&mut self) {
        // CachedFile contains a 256×256 grayscale buffer (~64 KiB). Cloning
        // every value here would temporarily duplicate that entire image cache,
        // which can exceed the application's memory budget on large scans.
        // Move the records out, build from the owned snapshot, then restore the
        // map without cloning any CachedFile or its pixel buffer.
        let files = std::mem::take(&mut self.files);
        let snapshot: Vec<CachedFile> = files.into_values().collect();
        self.groups = build_groups(&snapshot, &self.config);
        self.group_members = self
            .groups
            .iter()
            .flat_map(|group| group.members.iter().map(|member| member.file))
            .collect();
        self.files = snapshot
            .into_iter()
            .map(|file| (file.info.id, file))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FileInfo, GroupId};
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    fn file(id: u64, hash: u64, width: u32) -> CachedFile {
        CachedFile {
            info: FileInfo {
                id: FileId(id),
                path: PathBuf::from(format!("{id}.png")),
                size: 10_000 + id,
                mtime: UNIX_EPOCH + Duration::from_secs(id),
                width,
                height: width,
                has_exif: false,
                ext: "png".into(),
            },
            dhash64: hash,
            phash64: hash,
            dhash256: [0; 32],
            gray256: Box::new([100; 256 * 256]),
            full_hash: None,
        }
    }

    fn assert_matches_batch(store: &GroupStore) {
        let snapshot: Vec<_> = store.files.values().cloned().collect();
        let expected = build_groups(&snapshot, &store.config);
        assert_eq!(store.groups(), expected.as_slice());
    }

    #[test]
    fn insertion_order_does_not_change_batch_result_or_group_ids() {
        let input = [
            file(1, 0b0000, 900),
            file(2, 0b0001, 800),
            file(3, 0b0011, 700),
            file(4, u64::MAX, 600),
            file(5, u64::MAX, 500),
        ];
        let config = ScanConfig::new(vec![]);
        let mut forward = GroupStore::new(config.clone());
        let mut reverse = GroupStore::new(config);

        for item in input.iter().cloned() {
            forward.upsert(item);
        }
        for item in input.iter().rev().cloned() {
            reverse.upsert(item);
        }

        assert_eq!(forward.groups(), reverse.groups());
        assert_matches_batch(&forward);
        assert_matches_batch(&reverse);
        assert_eq!(forward.groups()[0].id, GroupId(1));
    }

    #[test]
    fn incremental_store_detects_phash_only_candidate() {
        let mut config = ScanConfig::new(vec![]);
        config.max_dist = 1;
        let mut store = GroupStore::new(config);

        let mut reference = file(1, 0, 900);
        let mut candidate = file(2, u64::MAX, 800);
        reference.phash64 = 0;
        candidate.phash64 = 1;

        store.upsert(reference);
        store.upsert(candidate);

        assert_eq!(store.groups().len(), 1);
        assert_eq!(store.groups()[0].members.len(), 2);
        assert_matches_batch(&store);
    }

    #[test]
    fn replacing_and_removing_files_matches_fresh_batch_grouping() {
        let mut store = GroupStore::new(ScanConfig::new(vec![]));
        store.upsert(file(1, 0, 900));
        store.upsert(file(2, 0, 800));
        store.upsert(file(3, u64::MAX, 700));
        assert_matches_batch(&store);

        // Replacing an ID must not leave the old hash in the derived groups.
        store.upsert(file(3, 0, 700));
        assert_matches_batch(&store);

        assert!(store.remove(FileId(2)));
        assert_matches_batch(&store);
        assert!(!store.remove(FileId(2)));
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn better_reference_revalidates_and_can_split_existing_group() {
        let mut config = ScanConfig::new(vec![]);
        config.max_dist = 1;
        let mut store = GroupStore::new(config);

        store.upsert(file(1, 0, 1000));
        store.upsert(file(2, 1, 800));
        assert_eq!(store.groups().len(), 1);
        assert_eq!(store.groups()[0].members[0].file, FileId(1));

        // A better image becomes the reference. It matches file 1 but not
        // file 2, so file 2 must be detached rather than retained transitively.
        store.upsert(file(3, 2, 2000));
        assert_eq!(store.groups().len(), 1);
        let members: Vec<_> = store.groups()[0]
            .members
            .iter()
            .map(|member| member.file)
            .collect();
        assert_eq!(members, vec![FileId(3), FileId(1)]);
        assert_matches_batch(&store);
    }

    #[test]
    fn batch_mutations_match_sequential_batch_grouping() {
        let input = vec![
            file(1, 0, 900),
            file(2, 1, 800),
            file(3, u64::MAX, 700),
            file(4, u64::MAX, 600),
        ];
        let mut batch = GroupStore::new(ScanConfig::new(vec![]));
        batch.upsert_many(input.clone());
        assert_matches_batch(&batch);

        let mut sequential = GroupStore::new(ScanConfig::new(vec![]));
        for item in input {
            sequential.upsert(item);
        }
        assert_eq!(batch.groups(), sequential.groups());

        assert_eq!(batch.remove_many([FileId(2), FileId(3), FileId(99)]), 2);
        assert_matches_batch(&batch);
        assert_eq!(batch.remove_many([FileId(99)]), 0);
        assert_matches_batch(&batch);
    }

    #[test]
    fn skipped_unrelated_mutations_remain_visible_to_later_candidates() {
        let mut store = GroupStore::new(ScanConfig::new(vec![]));
        store.upsert(file(1, 0, 900));
        store.upsert(file(2, u64::MAX, 800));
        assert!(store.groups().is_empty());
        assert_matches_batch(&store);

        // The first two files were unrelated, so no group rebuild was needed.
        // A later file must still discover the earlier hash through the index.
        store.upsert(file(3, 1, 1100));
        assert_eq!(store.groups().len(), 1);
        assert_eq!(
            store.groups()[0]
                .members
                .iter()
                .map(|m| m.file)
                .collect::<Vec<_>>(),
            vec![FileId(3), FileId(1)]
        );
        assert_matches_batch(&store);

        // Removing an ungrouped hash leaves a stale BK-tree node, which must
        // not be treated as an active candidate after its count reaches zero.
        let mut stale = GroupStore::new(ScanConfig::new(vec![]));
        stale.upsert(file(10, 0, 900));
        stale.remove(FileId(10));
        stale.upsert(file(11, u64::MAX, 800));
        stale.upsert(file(12, 1, 700));
        assert!(stale.groups().is_empty());
        assert_matches_batch(&stale);
    }

    #[test]
    fn membership_index_tracks_rebuilds_and_unrelated_mutations() {
        let mut store = GroupStore::new(ScanConfig::new(vec![]));
        store.upsert(file(1, 0, 900));
        store.upsert(file(2, 0, 800));

        assert!(store.group_members.contains(&FileId(1)));
        assert!(store.group_members.contains(&FileId(2)));

        // An unrelated insertion must not disturb the current membership index.
        store.upsert(file(3, u64::MAX, 700));
        assert!(store.group_members.contains(&FileId(1)));
        assert!(store.group_members.contains(&FileId(2)));
        assert!(!store.group_members.contains(&FileId(3)));

        // Replacing a grouped file with a hash far from every other file
        // (Hamming distance 32 from both 0 and u64::MAX) rebuilds and removes
        // it. Reusing u64::MAX here would match file 3 and form a new group.
        store.upsert(file(2, 0x0000_0000_ffff_ffff, 800));
        assert!(!store.group_members.contains(&FileId(1)));
        assert!(!store.group_members.contains(&FileId(2)));
        assert!(!store.group_members.contains(&FileId(3)));

        store.upsert(file(4, u64::MAX, 600));
        assert!(store.group_members.contains(&FileId(3)));
        assert!(store.group_members.contains(&FileId(4)));
        assert!(store.remove(FileId(3)));
        assert!(store.group_members.is_empty());
    }

    #[test]
    fn reclaimable_bytes_sum_all_non_reference_members() {
        let mut store = GroupStore::new(ScanConfig::new(vec![]));
        store.upsert(file(1, 0, 900));
        store.upsert(file(2, 0, 800));
        store.upsert(file(3, 0, 700));
        store.upsert(file(4, u64::MAX, 600));

        // The best-ranked member is retained; only the other two are reclaimable.
        assert_eq!(store.reclaimable_bytes(), (10_000 + 2) + (10_000 + 3));

        assert!(store.remove(FileId(2)));
        assert_eq!(store.reclaimable_bytes(), 10_000 + 3);
        assert!(store.remove(FileId(3)));
        assert_eq!(store.reclaimable_bytes(), 0);
    }

    #[test]
    fn empty_and_single_file_stores_have_no_duplicate_groups() {
        let mut store = GroupStore::new(ScanConfig::new(vec![]));
        assert!(store.is_empty());
        assert!(store.groups().is_empty());
        store.upsert(file(1, 0, 100));
        assert_eq!(store.len(), 1);
        assert!(store.groups().is_empty());
        assert!(store.remove(FileId(1)));
        assert!(store.is_empty());
        assert!(store.groups().is_empty());
    }
}

#[cfg(test)]
mod randomized_invariant_tests {
    use super::*;
    use crate::matcher::verify_near;
    use crate::rank::cmp_quality_with;
    use crate::types::{FileInfo, MatchKind};
    use std::cmp::Ordering;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    fn cached(id: u64, hash: u64, width: u32) -> CachedFile {
        CachedFile {
            info: FileInfo {
                id: FileId(id),
                path: PathBuf::from(format!("random-{id}.png")),
                size: 20_000 + id,
                mtime: UNIX_EPOCH + Duration::from_secs(id),
                width,
                height: width,
                has_exif: id.is_multiple_of(3),
                ext: "png".into(),
            },
            dhash64: hash,
            phash64: hash,
            dhash256: [((id.wrapping_mul(17)) & 0xff) as u8; 32],
            gray256: Box::new([((id * 13) % 256) as u8; 256 * 256]),
            full_hash: None,
        }
    }

    fn assert_group_invariants(store: &GroupStore, live: &BTreeMap<FileId, CachedFile>) {
        let mut seen = std::collections::HashSet::new();

        for group in store.groups() {
            assert!(
                group.members.len() >= 2,
                "group {:?} has fewer than two members",
                group.id
            );

            let reference = &live[&group.members[0].file];
            assert_eq!(group.members[0].kind, MatchKind::Reference);

            for member in &group.members {
                assert!(
                    seen.insert(member.file),
                    "file {:?} appears in more than one group",
                    member.file
                );
                assert!(
                    live.contains_key(&member.file),
                    "group contains a file absent from the live snapshot"
                );
            }

            for member in &group.members {
                let candidate = &live[&member.file];
                assert!(
                    cmp_quality_with(
                        &candidate.info,
                        &reference.info,
                        store.config.mtime_tie_break,
                    ) != Ordering::Less,
                    "reference {:?} is not the highest-quality member of group {:?}",
                    reference.info.id,
                    group.id
                );
            }

            for member in group.members.iter().skip(1) {
                if member.kind == MatchKind::Near {
                    let candidate = &live[&member.file];
                    assert!(
                        verify_near(reference, candidate, &store.config),
                        "near member {:?} does not directly match reference {:?}",
                        member.file,
                        reference.info.id
                    );
                }
            }
        }
    }

    #[test]
    fn randomized_upsert_remove_sequences_always_match_batch_grouping() {
        let mut config = ScanConfig::new(vec![]);
        config.max_dist = 8;
        let mut store = GroupStore::new(config.clone());
        let mut live = BTreeMap::<FileId, CachedFile>::new();

        // Small deterministic PRNG: reproducible on Linux and Windows, no extra dependency.
        let mut state = 0xD1B5_4A32_D192_ED03_u64;
        for step in 0..160_u64 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let id = (state >> 32) % 24 + 1;
            let operation = (state >> 24) % 4;

            if operation <= 2 {
                let hash = match (state >> 16) % 5 {
                    0 => 0,
                    1 => u64::MAX,
                    2 => 0x0000_0000_0000_00ff,
                    3 => 0x0000_0000_0000_ff00,
                    _ => state.rotate_left(11),
                };
                let width = 400 + ((state >> 8) % 1_600) as u32;
                let item = cached(id, hash, width);
                store.upsert(item.clone());
                live.insert(FileId(id), item);
            } else {
                let removed = store.remove(FileId(id));
                let expected = live.remove(&FileId(id)).is_some();
                assert_eq!(removed, expected, "remove result diverged at step {step}");
            }

            let snapshot: Vec<_> = live.values().cloned().collect();
            let expected = build_groups(&snapshot, &config);
            assert_eq!(
                store.groups(),
                expected.as_slice(),
                "incremental store diverged from batch grouping at step {step}"
            );
            assert_eq!(store.len(), live.len());
            assert_group_invariants(&store, &live);
        }
    }
    #[test]
    fn randomized_batch_mutations_match_fresh_grouping() {
        let mut config = ScanConfig::new(vec![]);
        config.max_dist = 8;
        let mut store = GroupStore::new(config.clone());
        let mut live = BTreeMap::<FileId, CachedFile>::new();

        // Exercise batch boundaries, duplicate IDs within one upsert batch,
        // repeated removals, and replacements while comparing with the
        // canonical batch builder after every operation.
        let mut state = 0xA076_1D64_78BD_642F_u64;
        for step in 0..120_u64 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);

            if state & 1 == 0 {
                let batch_len = ((state >> 8) % 5 + 1) as usize;
                let mut batch = Vec::with_capacity(batch_len);
                for offset in 0..batch_len {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    let id = (state >> 32) % 20 + 1;
                    let hash = match (state >> 16) % 4 {
                        0 => 0,
                        1 => u64::MAX,
                        2 => 0x0000_0000_0000_00ff,
                        _ => state.rotate_left(9),
                    };
                    let width = 300 + ((state >> 12) % 1_700) as u32;
                    let item = cached(id, hash, width);
                    live.insert(FileId(id), item.clone());
                    batch.push(item);
                    // Keep this branch deliberately capable of inserting the
                    // same FileId more than once in a single upsert_many call.
                    if offset == 0 && batch_len > 1 && state & 4 == 0 {
                        let replacement = cached(id, hash ^ 1, width + 1);
                        live.insert(FileId(id), replacement.clone());
                        batch.push(replacement);
                    }
                }
                store.upsert_many(batch);
            } else {
                let count = ((state >> 20) % 6 + 1) as usize;
                let ids: Vec<_> = (0..count)
                    .map(|offset| FileId(((state >> (offset * 5)) % 20) + 1))
                    .collect();
                let expected_removed = ids
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .filter(|id| live.remove(id).is_some())
                    .count();
                assert_eq!(
                    store.remove_many(ids),
                    expected_removed,
                    "remove_many count diverged at step {step}"
                );
            }

            let snapshot: Vec<_> = live.values().cloned().collect();
            let expected = build_groups(&snapshot, &config);
            assert_eq!(
                store.groups(),
                expected.as_slice(),
                "batch mutations diverged from fresh grouping at step {step}"
            );
            assert_eq!(store.len(), live.len());
            assert_group_invariants(&store, &live);
        }
    }
}
