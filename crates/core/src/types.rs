use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Stable file identifier (maps to cache SQLite rowid once cached).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u64);

/// Monotonically increasing group identifier within a single scan session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u64);

/// Metadata for a decoded image file.
///
/// `width` and `height` reflect EXIF Orientation (swapped for orientations 5..=8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub id: FileId,
    pub path: PathBuf,
    pub size: u64,
    pub mtime: SystemTime,
    pub width: u32,
    pub height: u32,
    pub has_exif: bool,
    pub ext: String,
}

impl FileInfo {
    /// Total pixel count after EXIF orientation normalization.
    pub fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// How a group member matches the group's reference image (`members[0]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Reference,
    Exact,
    SamePixels,
    Near,
}

/// A member entry inside a duplicate [`Group`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    pub file: FileId,
    pub kind: MatchKind,
    pub dist64: Option<u32>,
}

/// A duplicate group sorted by quality rank; `members[0]` is always the reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: GroupId,
    pub members: Vec<Member>,
}

/// Live progress counters emitted during scanning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub walked: u64,
    pub hashed: u64,
    pub skipped: u64,
    pub groups: u64,
    pub reclaimable_bytes: u64,
    pub eta_seconds: Option<u64>,
}

/// Final statistics emitted when a scan completes or stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub walked: u64,
    pub hashed: u64,
    pub skipped: u64,
    pub groups: u64,
    pub reclaimable_bytes: u64,
    pub elapsed_ms: u64,
}

/// A file or directory skipped during scanning along with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedFile {
    pub path: PathBuf,
    pub reason: String,
}

/// Incremental events emitted by the scanner to UI/CLI consumers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanEvent {
    Progress(Progress),
    GroupAdded(Group),
    GroupChanged { id: GroupId, group: Group },
    GroupRemoved(GroupId),
    Skipped(SkippedFile),
    Finished(Summary),
}

/// Appends skipped-file diagnostics to an agent/user-visible text log.
/// Existing entries are preserved; paths and reasons are kept on one line.
pub fn append_skipped_log(path: &Path, skipped: &[SkippedFile]) -> io::Result<()> {
    if skipped.is_empty() {
        return Ok(());
    }

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    for item in skipped {
        let file_path = item
            .path
            .to_string_lossy()
            .replace('\r', " ")
            .replace('\n', " ")
            .replace('\t', " ");
        let reason = item
            .reason
            .replace('\r', " ")
            .replace('\n', " ")
            .replace('\t', " ");
        writeln!(file, "{file_path}\t{reason}")?;
    }
    file.flush()
}

#[cfg(test)]
mod skipped_log_tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn appends_skipped_entries_without_truncating_existing_log() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("skipped.txt");
        std::fs::write(&path, "previous entry\n").unwrap();

        append_skipped_log(
            &path,
            &[SkippedFile {
                path: PathBuf::from("ảnh lớn.jpg"),
                reason: "exceeds 200 MiB".to_owned(),
            }],
        )
        .unwrap();

        let contents = std::fs::read_to_string(path).unwrap();
        assert!(contents.starts_with("previous entry\n"));
        assert!(contents.contains("ảnh lớn.jpg\texceeds 200 MiB"));
    }
}
