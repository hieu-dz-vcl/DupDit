//! Finds versions of the same image (ADR-020): decode + normalize → pHash
//! candidate retrieval → SSIM verification → deterministic reference-based grouping.
//!
//! Pipeline:
//!
//! 1. **Exact fast path.** Byte-identical files (same size and BLAKE3 digest, via
//!    [`crate::exact`]) form a cluster that is decoded once. It is an internal
//!    shortcut, not a product mode: the cluster representative still goes through
//!    pHash + SSIM so it can be joined with recompressed or resized versions.
//! 2. **Pass 1.** Every cluster representative is decoded once (in parallel) to get
//!    its displayed size, EXIF flag and pHash. No pixel buffer is kept.
//! 3. **Candidates.** A brute-force `u64` XOR + `count_ones()` scan finds pairs within
//!    `phash_max_distance`. It is exact by construction; an index is added only if a
//!    benchmark shows this scan is a bottleneck, and must then match this scan's recall.
//! 4. **Pass 2.** Only images that appear in a candidate pair are decoded again to
//!    build their luma images, kept in a byte-bounded LRU cache.
//! 5. **Verification.** A pair must pass the aspect-ratio gate and then SSIM.
//! 6. **Grouping.** Nodes are visited in quality order ([`crate::rank::cmp_quality_with`]);
//!    the first node not yet in a group is the reference and only nodes that verify
//!    *directly* against it join. A and C are never grouped merely because both match B.
//!
//! Undecodable, oversized or too-small files are reported in `skipped`, never fatal.
//! Every threshold is provisional (see [`MatchingThresholds`]).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use thiserror::Error;

use crate::config::{MAX_IMAGE_FILE_BYTES, ScanConfig};
use crate::decode::{DecodeError, MemoryBudget, decode_file};
use crate::exact::find_exact_groups;
use crate::normalize::{LumaImage, aspect_ratio_within, luma_thumbnail};
use crate::phash::{hamming64, phash64};
use crate::rank::cmp_quality_with;
use crate::ssim::compare_luma;
use crate::types::{FileId, FileInfo, SkippedFile};
use crate::validation::validate_matching;
use crate::walk::WalkedFile;

/// Upper bound for luma images kept between SSIM comparisons.
const THUMBNAIL_CACHE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum MatchError {
    #[error("invalid matching thresholds: {0}")]
    InvalidThresholds(String),
}

/// One image in a result group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRecord {
    pub path: PathBuf,
    pub size: u64,
    /// Displayed size (after EXIF Orientation).
    pub width: u32,
    pub height: u32,
}

/// Why a member belongs to its group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MatchReason {
    /// Byte-identical to the group's reference (internal fast path).
    ByteIdentical,
    /// Verified directly against the reference by pHash candidate + SSIM.
    PhashSsim { phash_distance: u32, ssim: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct VersionMember {
    pub image: ImageRecord,
    pub reason: MatchReason,
}

/// A reference image and the versions that verified directly against it.
///
/// `members` excludes the reference. It lists the reference's byte-identical
/// copies first, then the verified versions in quality order.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionGroup {
    pub reference: ImageRecord,
    pub members: Vec<VersionMember>,
}

impl VersionGroup {
    /// Number of images in the group, including the reference.
    pub fn len(&self) -> usize {
        self.members.len() + 1
    }

    pub fn is_empty(&self) -> bool {
        false
    }
}

/// Counters for benchmarking (candidate volume, SSIM work, decodes).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchStats {
    pub input_files: usize,
    /// Byte-identical clusters that contain more than one file.
    pub exact_clusters: usize,
    /// Images decoded in pass 1 (one per cluster).
    pub pass1_decodes: usize,
    /// Pairs within the pHash radius.
    pub candidate_pairs: u64,
    pub ssim_comparisons: u64,
    /// Pass-2 decodes that built a luma image (cache misses).
    pub pass2_decodes: u64,
}

#[derive(Debug, Default)]
pub struct MatchOutcome {
    pub groups: Vec<VersionGroup>,
    pub skipped: Vec<SkippedFile>,
    pub stats: MatchStats,
}

/// Runs the whole pipeline over `files`. Read-only: no file is written or modified.
///
/// The result does not depend on the order of `files`.
pub fn find_version_groups(
    files: &[WalkedFile],
    config: &ScanConfig,
) -> Result<MatchOutcome, MatchError> {
    if let Err(issues) = validate_matching(&config.matching) {
        let message = issues
            .iter()
            .map(|issue| format!("{}: {}", issue.field, issue.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(MatchError::InvalidThresholds(message));
    }

    let mut outcome = MatchOutcome::default();
    outcome.stats.input_files = files.len();

    let inputs = prepare_inputs(files, &mut outcome.skipped);
    let clusters = build_clusters(&inputs, &mut outcome);
    outcome.stats.exact_clusters = clusters.iter().filter(|c| c.len() > 1).count();

    let budget = MemoryBudget::new(config.mem_budget_bytes);
    let threads = config
        .cpu_threads
        .or_else(|| thread::available_parallelism().ok().map(usize::from))
        .unwrap_or(1)
        .max(1);
    let analyses = parallel_map(&clusters, threads, |cluster| {
        analyze(&cluster[0].file, config, &budget)
    });
    outcome.stats.pass1_decodes = analyses.len();

    let mut nodes = Vec::new();
    let mut next_id = 0u64;
    for (cluster, analysis) in clusters.into_iter().zip(analyses) {
        match analysis {
            Ok(meta) => {
                let mut members: Vec<Member> = cluster
                    .into_iter()
                    .map(|input| {
                        next_id += 1;
                        Member {
                            info: FileInfo {
                                id: FileId(next_id),
                                path: input.key,
                                size: input.file.size,
                                mtime: input.file.mtime,
                                width: meta.width,
                                height: meta.height,
                                has_exif: meta.has_exif,
                                ext: input.file.ext,
                            },
                            display: input.file.path,
                        }
                    })
                    .collect();
                members.sort_by(|a, b| cmp_quality_with(&a.info, &b.info, config.mtime_tie_break));
                nodes.push(Node {
                    members,
                    phash: meta.phash,
                });
            }
            Err(reason) => {
                for input in cluster {
                    outcome.skipped.push(SkippedFile {
                        path: input.file.path,
                        reason: reason.clone(),
                    });
                }
            }
        }
    }
    nodes.sort_by(|a, b| {
        cmp_quality_with(
            &a.members[0].info,
            &b.members[0].info,
            config.mtime_tie_break,
        )
    });

    let hashes: Vec<u64> = nodes.iter().map(|node| node.phash).collect();
    let has_copies: Vec<bool> = nodes.iter().map(|node| node.members.len() > 1).collect();
    let mut verifier = Verifier::new(&nodes, config, budget);
    let raw_groups = group_in_order(
        &hashes,
        &has_copies,
        config.matching.phash_max_distance,
        |reference, candidate| verifier.verify(reference, candidate),
        &mut outcome.stats.candidate_pairs,
    );
    outcome.stats.ssim_comparisons = verifier.ssim_comparisons;
    outcome.stats.pass2_decodes = verifier.decodes;
    outcome.skipped.append(&mut verifier.skipped);

    outcome.groups = raw_groups
        .iter()
        .map(|raw| assemble_group(&nodes, raw))
        .collect();
    outcome.skipped.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(outcome)
}

struct Input {
    /// Canonical path: the deterministic identity used for ordering and de-duplication.
    key: PathBuf,
    file: WalkedFile,
}

/// Drops oversized and unresolvable files, de-duplicates by canonical path and
/// returns the rest sorted by it, so nothing downstream depends on input order.
fn prepare_inputs(files: &[WalkedFile], skipped: &mut Vec<SkippedFile>) -> Vec<Input> {
    let mut inputs = Vec::with_capacity(files.len());
    for file in files {
        if file.size > MAX_IMAGE_FILE_BYTES {
            skipped.push(SkippedFile {
                path: file.path.clone(),
                reason: DecodeError::FileTooLarge {
                    size: file.size,
                    limit: MAX_IMAGE_FILE_BYTES,
                }
                .to_string(),
            });
            continue;
        }
        match fs::canonicalize(&file.path) {
            Ok(key) => inputs.push(Input {
                key,
                file: file.clone(),
            }),
            Err(error) => skipped.push(SkippedFile {
                path: file.path.clone(),
                reason: format!("cannot resolve path: {error}"),
            }),
        }
    }
    inputs.sort_by(|a, b| a.key.cmp(&b.key));
    inputs.dedup_by(|later, earlier| later.key == earlier.key);
    inputs
}

/// Groups byte-identical files. Each cluster is sorted by canonical path; clusters
/// are sorted by their first member.
fn build_clusters(inputs: &[Input], outcome: &mut MatchOutcome) -> Vec<Vec<Input>> {
    let walked: Vec<WalkedFile> = inputs.iter().map(|input| input.file.clone()).collect();
    let exact = find_exact_groups(&walked);

    let by_path: HashMap<&PathBuf, &Input> = inputs
        .iter()
        .map(|input| (&input.file.path, input))
        .collect();
    let take = |file: &WalkedFile| {
        let input = by_path[&file.path];
        Input {
            key: input.key.clone(),
            file: input.file.clone(),
        }
    };

    let mut claimed: HashSet<&PathBuf> = HashSet::new();
    let mut clusters: Vec<Vec<Input>> = Vec::new();
    for group in &exact.groups {
        let mut members: Vec<Input> = group.members.iter().map(&take).collect();
        members.sort_by(|a, b| a.key.cmp(&b.key));
        claimed.extend(group.members.iter().map(|member| &member.path));
        clusters.push(members);
    }
    for item in &exact.skipped {
        claimed.insert(&item.path);
        outcome.skipped.push(item.clone());
    }
    for input in inputs {
        if !claimed.contains(&input.file.path) {
            clusters.push(vec![take(&input.file)]);
        }
    }
    clusters.sort_by(|a, b| a[0].key.cmp(&b[0].key));
    clusters
}

struct Meta {
    width: u32,
    height: u32,
    has_exif: bool,
    phash: u64,
}

/// Pass 1 for one cluster: decode, filter, hash. `Err` is the skip reason.
fn analyze(file: &WalkedFile, config: &ScanConfig, budget: &MemoryBudget) -> Result<Meta, String> {
    let decoded =
        decode_file(&file.path, budget).map_err(|error| format!("decode error: {error}"))?;
    if decoded.width.min(decoded.height) < config.min_short_side {
        return Err(format!(
            "short side below minimum ({} px)",
            config.min_short_side
        ));
    }
    Ok(Meta {
        width: decoded.width,
        height: decoded.height,
        has_exif: decoded.has_exif,
        phash: phash64(&decoded.gray256),
    })
}

struct Member {
    /// `info.path` is the canonical path (ordering key); `display` is the path as given.
    info: FileInfo,
    display: PathBuf,
}

/// A cluster of byte-identical files that share one decode. `members[0]` is the
/// best-ranked file and represents the node.
struct Node {
    members: Vec<Member>,
    phash: u64,
}

struct RawMatch {
    position: usize,
    distance: u32,
    ssim: f64,
}

struct RawGroup {
    reference: usize,
    matches: Vec<RawMatch>,
}

/// Deterministic reference-based grouping over nodes already in quality order.
///
/// The first node not yet in a group is the reference. Only later, ungrouped nodes
/// whose pHash lies within `radius` *and* that `verify` against the reference
/// directly join it; there is no transitive closure. A reference without matches
/// forms a group only when it has byte-identical copies.
fn group_in_order(
    hashes: &[u64],
    has_copies: &[bool],
    radius: u32,
    mut verify: impl FnMut(usize, usize) -> Option<f64>,
    candidate_pairs: &mut u64,
) -> Vec<RawGroup> {
    let mut consumed = vec![false; hashes.len()];
    let mut groups = Vec::new();
    for reference in 0..hashes.len() {
        if consumed[reference] {
            continue;
        }
        let mut matches = Vec::new();
        for candidate in (reference + 1)..hashes.len() {
            if consumed[candidate] {
                continue;
            }
            let distance = hamming64(hashes[reference], hashes[candidate]);
            if distance > radius {
                continue;
            }
            *candidate_pairs += 1;
            if let Some(ssim) = verify(reference, candidate) {
                matches.push(RawMatch {
                    position: candidate,
                    distance,
                    ssim,
                });
            }
        }
        if matches.is_empty() && !has_copies[reference] {
            continue;
        }
        consumed[reference] = true;
        for found in &matches {
            consumed[found.position] = true;
        }
        groups.push(RawGroup { reference, matches });
    }
    groups
}

fn record(member: &Member) -> ImageRecord {
    ImageRecord {
        path: member.display.clone(),
        size: member.info.size,
        width: member.info.width,
        height: member.info.height,
    }
}

fn assemble_group(nodes: &[Node], raw: &RawGroup) -> VersionGroup {
    let reference = &nodes[raw.reference];
    let mut members: Vec<VersionMember> = reference.members[1..]
        .iter()
        .map(|copy| VersionMember {
            image: record(copy),
            reason: MatchReason::ByteIdentical,
        })
        .collect();
    for found in &raw.matches {
        let reason = MatchReason::PhashSsim {
            phash_distance: found.distance,
            ssim: found.ssim,
        };
        members.extend(
            nodes[found.position]
                .members
                .iter()
                .map(|member| VersionMember {
                    image: record(member),
                    reason,
                }),
        );
    }
    VersionGroup {
        reference: record(&reference.members[0]),
        members,
    }
}

/// Pass 2: aspect-ratio gate, luma-image cache and SSIM.
struct Verifier<'a> {
    nodes: &'a [Node],
    config: &'a ScanConfig,
    budget: MemoryBudget,
    cache: ThumbnailCache,
    failed: HashSet<usize>,
    skipped: Vec<SkippedFile>,
    ssim_comparisons: u64,
    decodes: u64,
}

impl<'a> Verifier<'a> {
    fn new(nodes: &'a [Node], config: &'a ScanConfig, budget: MemoryBudget) -> Self {
        Self {
            nodes,
            config,
            budget,
            cache: ThumbnailCache::new(THUMBNAIL_CACHE_BYTES),
            failed: HashSet::new(),
            skipped: Vec::new(),
            ssim_comparisons: 0,
            decodes: 0,
        }
    }

    /// Mean SSIM when `candidate` is accepted against `reference`, otherwise `None`.
    fn verify(&mut self, reference: usize, candidate: usize) -> Option<f64> {
        let thresholds = &self.config.matching;
        let size_of = |node: &Node| (node.members[0].info.width, node.members[0].info.height);
        if !aspect_ratio_within(
            size_of(&self.nodes[reference]),
            size_of(&self.nodes[candidate]),
            thresholds.max_aspect_ratio_diff,
        ) {
            return None;
        }
        let left = self.luma(reference)?;
        let right = self.luma(candidate)?;
        self.ssim_comparisons += 1;
        let score = compare_luma(&left, &right, &self.config.matching)?;
        (score >= self.config.matching.ssim_min_score).then_some(score)
    }

    fn luma(&mut self, position: usize) -> Option<Arc<LumaImage>> {
        if self.failed.contains(&position) {
            return None;
        }
        if let Some(image) = self.cache.get(position) {
            return Some(image);
        }
        let node = &self.nodes[position];
        let expected = (node.members[0].info.width, node.members[0].info.height);
        let failure = match decode_file(&node.members[0].display, &self.budget) {
            Ok(decoded) if (decoded.width, decoded.height) == expected => {
                self.decodes += 1;
                let image = Arc::new(luma_thumbnail(&decoded, self.config.matching.ssim_max_dim));
                self.cache.insert(position, Arc::clone(&image));
                return Some(image);
            }
            Ok(_) => "image changed while scanning".to_owned(),
            Err(error) => format!("decode error: {error}"),
        };
        self.failed.insert(position);
        self.skipped
            .extend(node.members.iter().map(|member| SkippedFile {
                path: member.display.clone(),
                reason: failure.clone(),
            }));
        None
    }
}

/// Least-recently-used cache of luma images bounded by total pixel bytes.
struct ThumbnailCache {
    entries: HashMap<usize, (Arc<LumaImage>, u64)>,
    bytes: usize,
    capacity: usize,
    clock: u64,
}

impl ThumbnailCache {
    fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
            capacity,
            clock: 0,
        }
    }

    fn get(&mut self, key: usize) -> Option<Arc<LumaImage>> {
        self.clock += 1;
        let clock = self.clock;
        self.entries.get_mut(&key).map(|(image, used)| {
            *used = clock;
            Arc::clone(image)
        })
    }

    fn insert(&mut self, key: usize, image: Arc<LumaImage>) {
        self.clock += 1;
        self.bytes += image.byte_len();
        if let Some((old, _)) = self.entries.insert(key, (image, self.clock)) {
            self.bytes -= old.byte_len();
        }
        while self.bytes > self.capacity && self.entries.len() > 1 {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(key, _)| *key);
            let Some(oldest) = oldest else { break };
            if let Some((evicted, _)) = self.entries.remove(&oldest) {
                self.bytes -= evicted.byte_len();
            }
        }
    }
}

/// Maps `items` with `threads` scoped workers; the output keeps the input order.
fn parallel_map<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    map: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let worker_count = threads.min(items.len()).max(1);
    let parts: Vec<Vec<(usize, R)>> = thread::scope(|scope| {
        let workers: Vec<_> = (0..worker_count)
            .map(|_| {
                scope.spawn(|| {
                    let mut part = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else { break };
                        part.push((index, map(item)));
                    }
                    part
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|e| std::panic::resume_unwind(e))
            })
            .collect()
    });

    let mut indexed: Vec<(usize, R)> = parts.into_iter().flatten().collect();
    indexed.sort_unstable_by_key(|(index, _)| *index);
    indexed.into_iter().map(|(_, value)| value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn run(
        hashes: &[u64],
        has_copies: &[bool],
        radius: u32,
        scores: &[((usize, usize), f64)],
    ) -> (Vec<RawGroup>, u64, Vec<(usize, usize)>) {
        let table: HashMap<_, _> = scores.iter().copied().collect();
        let mut calls = Vec::new();
        let mut candidates = 0;
        let groups = group_in_order(
            hashes,
            has_copies,
            radius,
            |a, b| {
                calls.push((a, b));
                table.get(&(a, b)).copied().filter(|score| *score >= 0.9)
            },
            &mut candidates,
        );
        (groups, candidates, calls)
    }

    #[test]
    fn a_matches_b_and_b_matches_c_does_not_pull_c_into_a_group() {
        // Positions are already in quality order: 0 = A (reference), 1 = B, 2 = C.
        let (groups, _, _) = run(
            &[0, 0, 0],
            &[false; 3],
            0,
            &[((0, 1), 0.95), ((1, 2), 0.95), ((0, 2), 0.50)],
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].reference, 0);
        let members: Vec<_> = groups[0].matches.iter().map(|m| m.position).collect();
        assert_eq!(members, [1], "C failed against the reference and stays out");
    }

    #[test]
    fn members_that_match_the_reference_join_even_if_they_differ_from_each_other() {
        let (groups, _, _) = run(
            &[0, 0, 0],
            &[false; 3],
            0,
            &[((0, 1), 0.95), ((0, 2), 0.95), ((1, 2), 0.10)],
        );
        assert_eq!(groups.len(), 1);
        let members: Vec<_> = groups[0].matches.iter().map(|m| m.position).collect();
        assert_eq!(members, [1, 2]);
    }

    #[test]
    fn grouped_images_are_never_offered_to_later_references() {
        // 0 matches 1; 1 would match 2 but is already a member, so 2 is only tried against 0.
        let (groups, _, calls) = run(
            &[0, 0, 0],
            &[false; 3],
            0,
            &[((0, 1), 0.95), ((1, 2), 0.95)],
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(calls, [(0, 1), (0, 2)]);
    }

    #[test]
    fn phash_radius_filters_candidates_before_verification() {
        let (groups, candidates, calls) = run(
            &[0, 0b111, u64::MAX],
            &[false; 3],
            3,
            &[((0, 1), 0.99), ((0, 2), 0.99), ((1, 2), 0.99)],
        );
        assert_eq!(candidates, 1);
        assert_eq!(
            calls,
            [(0, 1)],
            "only the pair within the radius is verified"
        );
        assert_eq!(groups.len(), 1);
    }

    #[test]
    fn unmatched_singletons_form_no_group_but_byte_identical_copies_do() {
        let (groups, _, _) = run(&[0, u64::MAX], &[false, false], 0, &[]);
        assert!(groups.is_empty());

        let (groups, _, _) = run(&[0, u64::MAX], &[true, false], 0, &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].reference, 0);
        assert!(groups[0].matches.is_empty());
    }

    #[test]
    fn full_radius_enumerates_every_pair() {
        let (_, candidates, _) = run(&[0, 1, 2, 3], &[false; 4], 64, &[]);
        assert_eq!(
            candidates, 6,
            "4 nodes, nothing verifies: C(4,2) pairs are tried"
        );
    }

    #[test]
    fn parallel_map_preserves_input_order_for_any_thread_count() {
        let items: Vec<u32> = (0..100).collect();
        for threads in [1, 3, 8, 1000] {
            let mapped = parallel_map(&items, threads, |v| v * 2);
            assert_eq!(mapped, items.iter().map(|v| v * 2).collect::<Vec<_>>());
        }
        assert!(parallel_map(&Vec::<u32>::new(), 4, |v| *v).is_empty());
    }

    #[test]
    fn thumbnail_cache_evicts_least_recently_used_within_its_byte_budget() {
        let image = |n: u32| {
            Arc::new(LumaImage {
                width: 10,
                height: 10,
                pixels: vec![n as u8; 100],
            })
        };
        let mut cache = ThumbnailCache::new(250);
        cache.insert(1, image(1));
        cache.insert(2, image(2));
        assert!(cache.get(1).is_some()); // 2 is now the oldest
        cache.insert(3, image(3));
        assert!(
            cache.get(2).is_none(),
            "least recently used entry is evicted"
        );
        assert!(cache.get(1).is_some() && cache.get(3).is_some());
        assert!(cache.bytes <= 250);
    }
}
