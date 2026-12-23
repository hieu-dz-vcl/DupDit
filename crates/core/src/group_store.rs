//! Stateful storage for scan results and deterministic duplicate groups.
//!
//! The public API accepts files as they arrive and supports replacing/removing
//! cached records. Group membership is rebuilt from the current snapshot after
//! each mutation so reference ranking, direct-reference verification and group
//! identifiers always follow the same rules as the batch implementation.
//! This deliberately favors correctness; a later optimization can update only
//! affected groups without changing this API.
use std::collections::BTreeMap;

use crate::cache::CachedFile;
use crate::config::ScanConfig;
use crate::group::build_groups;
use crate::types::{FileId, Group};

/// Owns the current scan snapshot and its derived duplicate groups.
pub struct GroupStore {
    config: ScanConfig,
    files: BTreeMap<FileId, CachedFile>,
    groups: Vec<Group>,
}

impl GroupStore {
    /// Creates an empty store using the scan's matching and ranking settings.
    pub fn new(config: ScanConfig) -> Self {
        Self {
            config,
            files: BTreeMap::new(),
            groups: Vec::new(),
        }
    }

    /// Inserts a newly scanned file or replaces the record with the same ID.
    ///
    /// Returns the current groups. The returned slice is valid until the next
    /// mutation of this store.
    pub fn upsert(&mut self, file: CachedFile) -> &[Group] {
        self.files.insert(file.info.id, file);
        self.rebuild();
        &self.groups
    }

    /// Inserts or replaces several files, rebuilding groups only once.
    ///
    /// This is the preferred ingestion path when a scanner produces a batch
    /// of decoded files. An empty iterator leaves the current groups untouched.
    pub fn upsert_many<I>(&mut self, files: I) -> &[Group]
    where
        I: IntoIterator<Item = CachedFile>,
    {
        let mut changed = false;
        for file in files {
            self.files.insert(file.info.id, file);
            changed = true;
        }
        if changed {
            self.rebuild();
        }
        &self.groups
    }

    /// Removes a file from the scan snapshot.
    ///
    /// Returns true if the ID existed. Groups are recomputed only when a file
    /// was actually removed.
    pub fn remove(&mut self, id: FileId) -> bool {
        if self.files.remove(&id).is_none() {
            return false;
        }
        self.rebuild();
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
        for id in ids {
            if self.files.remove(&id).is_some() {
                removed += 1;
            }
        }
        if removed > 0 {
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

    fn rebuild(&mut self) {
        // CachedFile contains a 256×256 grayscale buffer (~64 KiB). Cloning
        // every value here would temporarily duplicate that entire image cache,
        // which can exceed the application's memory budget on large scans.
        // Move the records out, build from the owned snapshot, then restore the
        // map without cloning any CachedFile or its pixel buffer.
        let files = std::mem::take(&mut self.files);
        let snapshot: Vec<CachedFile> = files.into_values().collect();
        self.groups = build_groups(&snapshot, &self.config);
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


    #[test]
    fn randomized_mutation_sequences_match_fresh_batch_oracle() {
        // Deterministic pseudo-random operations exercise inserts, replacements,
        // removals and re-inserts. The batch implementation is the correctness
        // oracle for every intermediate GroupStore snapshot.
        let mut state = 0x6a09_e667_f3bc_c909u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let mut store = GroupStore::new({
            let mut config = ScanConfig::new(vec![]);
            config.max_dist = 3;
            config.dist256_mult = 4;
            config.block_max = 8.5;
            config
        });

        for step in 0..120u64 {
            let id = next() % 24 + 1;
            match next() % 5 {
                0 => {
                    store.remove(FileId(id));
                }
                1 => {
                    // Occasionally remove a small batch to cover the bulk path.
                    let other = next() % 24 + 1;
                    store.remove_many([FileId(id), FileId(other)]);
                }
                _ => {
                    let hash = next() & 0x0f;
                    let width = 400 + (next() % 8) as u32 * 100;
                    let mut candidate = file(id, hash, width);
                    candidate.dhash256[0] = (hash & 0xff) as u8;
                    candidate.gray256 = Box::new([100 + (hash % 3) as u8; 256 * 256]);
                    if step % 7 == 0 {
                        // Include occasional duplicate IDs in one ingestion batch.
                        let replacement = file(id, next() & 0x0f, width + 100);
                        store.upsert_many([candidate, replacement]);
                    } else {
                        store.upsert(candidate);
                    }
                }
            }
            assert_matches_batch(&store);
        }
    }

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
