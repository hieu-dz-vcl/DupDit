pub mod config;
pub mod platform;

use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u64);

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Reference,
    Exact,
    SamePixels,
    Near,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub file: FileId,
    pub kind: MatchKind,
    pub dist64: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: GroupId,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub visited: u64,
    pub hashed: u64,
    pub group_count: u64,
    pub estimated_seconds_remaining: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub visited: u64,
    pub hashed: u64,
    pub skipped: u64,
    pub group_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanEvent {
    Progress(Progress),
    GroupAdded(Group),
    GroupChanged { id: GroupId, group: Group },
    GroupRemoved(GroupId),
    Skipped { path: PathBuf, reason: String },
    Finished(Summary),
}
