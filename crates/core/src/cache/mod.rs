//! Persistent SQLite cache for decoded image data and perceptual hashes.

use std::ffi::OsString;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use thiserror::Error;

use crate::config::HASH_VERSION;
use crate::decode::{Decoded, GRAY_PIXELS};
use crate::hash::{dhash64, dhash256};
use crate::types::{FileId, FileInfo, SkippedFile};

const SCHEMA_VERSION: u32 = 1;
const DEFAULT_BATCH_SIZE: usize = 50;

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("lỗi SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("lỗi I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("lỗi nén dữ liệu cache: {0}")]
    Compression(String),
    #[error("dữ liệu cache không hợp lệ: {0}")]
    Corrupt(String),
    #[error("schema cache mới hơn phiên bản chương trình ({found} > {supported})")]
    NewerSchema { found: u32, supported: u32 },
    #[error("dung lượng file vượt giới hạn SQLite")]
    SizeOutOfRange,
    #[error("thời gian sửa đổi vượt giới hạn cache")]
    TimestampOutOfRange,
}

/// One decoded image ready to be persisted.
pub struct CacheInput {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: SystemTime,
    pub ext: String,
    pub decoded: Decoded,
    pub full_hash: Option<[u8; 32]>,
}

impl CacheInput {
    pub fn new(path: PathBuf, size: u64, mtime: SystemTime, ext: String, decoded: Decoded) -> Self {
        Self {
            path,
            size,
            mtime,
            ext,
            decoded,
            full_hash: None,
        }
    }

    pub fn with_full_hash(mut self, full_hash: [u8; 32]) -> Self {
        self.full_hash = Some(full_hash);
        self
    }
}

/// A decoded image and its hashes loaded from SQLite.
#[derive(Clone, PartialEq, Eq)]
pub struct CachedFile {
    pub info: FileInfo,
    pub dhash64: u64,
    pub dhash256: [u8; 32],
    pub gray256: Box<[u8; GRAY_PIXELS]>,
    pub full_hash: Option<[u8; 32]>,
}

impl std::fmt::Debug for CachedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedFile")
            .field("info", &self.info)
            .field("dhash64", &self.dhash64)
            .field("dhash256", &self.dhash256)
            .field("full_hash", &self.full_hash)
            .finish_non_exhaustive()
    }
}

/// SQLite cache. A single instance is intended to be owned by the cache writer.
pub struct Cache {
    connection: Connection,
}

impl Cache {
    /// Opens or initializes a cache database, enabling WAL and NORMAL sync mode.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, CacheError> {
        let connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;

        initialize_schema(&connection)?;
        Ok(Self { connection })
    }

    /// Looks up a file only when its path, size, and nanosecond mtime all match.
    pub fn get(
        &self,
        path: &Path,
        size: u64,
        mtime: SystemTime,
    ) -> Result<Option<CachedFile>, CacheError> {
        let size_sql = i64::try_from(size).map_err(|_| CacheError::SizeOutOfRange)?;
        let mtime_ns = system_time_to_ns(mtime)?;
        let path_bytes = encode_path(path);
        self.connection
            .query_row(
                "SELECT id, width, height, has_exif, ext, dhash64, dhash256,
                        gray256, full_hash
                 FROM files
                 WHERE path = ?1 AND size = ?2 AND mtime_ns = ?3",
                params![path_bytes, size_sql, mtime_ns],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, u32>(1)?,
                        row.get::<_, u32>(2)?,
                        row.get::<_, bool>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, Vec<u8>>(6)?,
                        row.get::<_, Vec<u8>>(7)?,
                        row.get::<_, Option<Vec<u8>>>(8)?,
                    ))
                },
            )
            .optional()?
            .map(
                |(id, width, height, has_exif, ext, hash64, hash256, gray, full_hash)| {
                    let id =
                        u64::try_from(id).map_err(|_| CacheError::Corrupt("id âm".to_owned()))?;
                    let hash256: [u8; 32] = hash256.try_into().map_err(|bytes: Vec<u8>| {
                        CacheError::Corrupt(format!("dHash256 có {} byte, cần 32", bytes.len()))
                    })?;
                    let gray = zstd::bulk::decompress(&gray, GRAY_PIXELS)
                        .map_err(|error| CacheError::Compression(error.to_string()))?;
                    let gray: Box<[u8; GRAY_PIXELS]> =
                        gray.into_boxed_slice()
                            .try_into()
                            .map_err(|gray: Box<[u8]>| {
                                CacheError::Corrupt(format!(
                                    "gray256 giải nén có {} byte, cần {GRAY_PIXELS}",
                                    gray.len()
                                ))
                            })?;
                    let full_hash = full_hash
                        .map(|bytes| {
                            bytes.try_into().map_err(|bytes: Vec<u8>| {
                                CacheError::Corrupt(format!(
                                    "full_hash có {} byte, cần 32",
                                    bytes.len()
                                ))
                            })
                        })
                        .transpose()?;

                    Ok(CachedFile {
                        info: FileInfo {
                            id: FileId(id),
                            path: path.to_path_buf(),
                            size,
                            mtime,
                            width,
                            height,
                            has_exif,
                            ext,
                        },
                        dhash64: u64::from_ne_bytes(hash64.to_ne_bytes()),
                        dhash256: hash256,
                        gray256: gray,
                        full_hash,
                    })
                },
            )
            .transpose()
    }

    /// Commits the provided records atomically. Use `store_batched` for long scans.
    pub fn store_batch(&mut self, entries: &[CacheInput]) -> Result<(), CacheError> {
        let transaction = self.connection.transaction()?;
        for entry in entries {
            insert_entry(&transaction, entry)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Commits scan results in groups of 50 so a process interruption loses at most
    /// the current uncommitted group.
    pub fn store_batched(&mut self, entries: &[CacheInput]) -> Result<(), CacheError> {
        for batch in entries.chunks(DEFAULT_BATCH_SIZE) {
            self.store_batch(batch)?;
        }
        Ok(())
    }

    /// Stores a skipped-file reason; the database remains the source of truth.
    pub fn record_skipped(&mut self, path: &Path, reason: &str) -> Result<(), CacheError> {
        self.connection.execute(
            "INSERT INTO skipped(path, reason, at) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET reason = excluded.reason, at = excluded.at",
            params![
                encode_path(path),
                reason,
                system_time_to_ns(SystemTime::now())?
            ],
        )?;
        Ok(())
    }

    pub fn skipped(&self) -> Result<Vec<SkippedFile>, CacheError> {
        let mut statement = self
            .connection
            .prepare("SELECT path, reason FROM skipped ORDER BY path")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, String>(1)?))
        })?;

        rows.map(|row| {
            let (path, reason) = row?;
            Ok(SkippedFile {
                path: decode_path(&path)?,
                reason,
            })
        })
        .collect()
    }

    /// Writes a human-readable snapshot of all skipped records.
    pub fn write_skipped_txt(&self, path: impl AsRef<Path>) -> Result<(), CacheError> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        for skipped in self.skipped()? {
            let path = skipped.path.to_string_lossy();
            writeln!(
                writer,
                "{}\t{}",
                escape_line(&path),
                escape_line(&skipped.reason)
            )?;
        }
        writer.flush()?;
        Ok(())
    }

    #[cfg(test)]
    fn schema_version(&self) -> Result<u32, CacheError> {
        read_meta(&self.connection, "schema_version")?
            .ok_or_else(|| CacheError::Corrupt("thiếu schema_version".to_owned()))?
            .parse()
            .map_err(|_| CacheError::Corrupt("schema_version không hợp lệ".to_owned()))
    }
}

/// Thread-safe, batching front end over [`Cache`] for the matching pipeline.
///
/// The cache is an optimization, so neither [`SharedCache::get`] nor
/// [`SharedCache::put`] fails the caller: a miss is returned for an unreadable entry
/// and an unsavable entry is dropped. Both are counted and reported by
/// [`SharedCache::warnings`] so a broken cache is never silent.
///
/// Writes are buffered (at most one batch of [`CacheInput`]s, so memory stays
/// bounded) and committed in batches; call [`SharedCache::flush`] to commit the rest.
pub struct SharedCache {
    path: PathBuf,
    state: Mutex<SharedState>,
}

struct SharedState {
    cache: Cache,
    pending: Vec<CacheInput>,
    writes_disabled: bool,
    read_errors: Problems,
    write_errors: Problems,
}

#[derive(Default)]
struct Problems {
    count: u64,
    first: Option<String>,
}

impl Problems {
    fn record(&mut self, error: &CacheError) {
        self.count += 1;
        self.first.get_or_insert_with(|| error.to_string());
    }
}

impl SharedState {
    fn flush_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let entries = std::mem::take(&mut self.pending);
        if self.cache.store_batch(&entries).is_ok() {
            return;
        }
        // A batch is atomic. Retry entry by entry so one bad entry (for example an
        // out-of-range mtime) does not cost the others.
        for (index, entry) in entries.iter().enumerate() {
            let Err(error) = self.cache.store_batch(std::slice::from_ref(entry)) else {
                continue;
            };
            self.write_errors.record(&error);
            if matches!(error, CacheError::Sqlite(_) | CacheError::Io(_)) {
                // The database itself is failing: stop instead of failing every batch.
                self.writes_disabled = true;
                self.write_errors.count += (entries.len() - index - 1) as u64;
                break;
            }
        }
    }
}

impl SharedCache {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, CacheError> {
        let path = path.into();
        let cache = Cache::open(&path)?;
        Ok(Self {
            path,
            state: Mutex::new(SharedState {
                cache,
                pending: Vec::new(),
                writes_disabled: false,
                read_errors: Problems::default(),
                write_errors: Problems::default(),
            }),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Cached entry for an unchanged file (same path, size and mtime). A failed or
    /// corrupt lookup is a miss; the caller decodes the file instead.
    pub fn get(&self, path: &Path, size: u64, mtime: SystemTime) -> Option<CachedFile> {
        let mut state = self.lock();
        match state.cache.get(path, size, mtime) {
            Ok(found) => found,
            Err(error) => {
                state.read_errors.record(&error);
                None
            }
        }
    }

    /// Queues an entry; a full batch is committed immediately.
    pub fn put(&self, entry: CacheInput) {
        let mut state = self.lock();
        if state.writes_disabled {
            state.write_errors.count += 1;
            return;
        }
        state.pending.push(entry);
        if state.pending.len() >= DEFAULT_BATCH_SIZE {
            state.flush_pending();
        }
    }

    /// Commits every queued entry.
    pub fn flush(&self) {
        self.lock().flush_pending();
    }

    /// One line per kind of problem seen so far; empty when the cache worked.
    pub fn warnings(&self) -> Vec<String> {
        let state = self.lock();
        let mut warnings = Vec::new();
        if let Some(first) = &state.read_errors.first {
            warnings.push(format!(
                "cache lookups failed and the files were decoded instead: {} (first error: {first})",
                state.read_errors.count
            ));
        }
        if let Some(first) = &state.write_errors.first {
            let stopped = if state.writes_disabled {
                "; further cache writes were stopped"
            } else {
                ""
            };
            warnings.push(format!(
                "cache entries not saved: {} (first error: {first}){stopped}",
                state.write_errors.count
            ));
        }
        warnings
    }

    fn lock(&self) -> MutexGuard<'_, SharedState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn initialize_schema(connection: &Connection) -> Result<(), CacheError> {
    let existing_schema = read_meta(connection, "schema_version")?;
    if let Some(value) = &existing_schema {
        let found = value
            .parse::<u32>()
            .map_err(|_| CacheError::Corrupt("schema_version không hợp lệ".to_owned()))?;
        if found > SCHEMA_VERSION {
            return Err(CacheError::NewerSchema {
                found,
                supported: SCHEMA_VERSION,
            });
        }
        if found < SCHEMA_VERSION {
            connection.execute_batch(
                "DROP TABLE IF EXISTS files;
                 DROP TABLE IF EXISTS skipped;
                 DROP TABLE IF EXISTS action_log;",
            )?;
        }
    }

    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS files (
            id INTEGER PRIMARY KEY,
            path BLOB NOT NULL,
            size INTEGER NOT NULL,
            mtime_ns INTEGER NOT NULL,
            width INTEGER NOT NULL,
            height INTEGER NOT NULL,
            has_exif INTEGER NOT NULL,
            ext TEXT NOT NULL,
            dhash64 INTEGER NOT NULL,
            dhash256 BLOB NOT NULL,
            gray256 BLOB NOT NULL,
            full_hash BLOB,
            UNIQUE(path, size, mtime_ns)
        );
        CREATE TABLE IF NOT EXISTS skipped (
            path BLOB PRIMARY KEY,
            reason TEXT NOT NULL,
            at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS action_log (
            id INTEGER PRIMARY KEY,
            at INTEGER,
            op TEXT,
            src BLOB,
            dst BLOB,
            size INTEGER,
            mtime_ns INTEGER,
            result TEXT
        );",
    )?;

    let current_schema = SCHEMA_VERSION.to_string();
    if existing_schema.as_deref() != Some(current_schema.as_str()) {
        set_meta(connection, "schema_version", &current_schema)?;
    }

    let stored_hash = read_meta(connection, "hash_version")?;
    let current_hash = HASH_VERSION.to_string();
    if stored_hash.as_deref() != Some(current_hash.as_str()) {
        connection.execute("DELETE FROM files", [])?;
        set_meta(connection, "hash_version", &current_hash)?;
    }

    Ok(())
}

fn insert_entry(transaction: &Transaction<'_>, entry: &CacheInput) -> Result<(), CacheError> {
    let size = i64::try_from(entry.size).map_err(|_| CacheError::SizeOutOfRange)?;
    let mtime_ns = system_time_to_ns(entry.mtime)?;
    let path = encode_path(&entry.path);
    let hash64 = i64::from_ne_bytes(dhash64(&entry.decoded.gray256).to_ne_bytes());
    let hash256 = dhash256(&entry.decoded.gray256);
    let gray = zstd::bulk::compress(&entry.decoded.gray256[..], 1)
        .map_err(|error| CacheError::Compression(error.to_string()))?;

    transaction.execute(
        "DELETE FROM files WHERE path = ?1 AND (size != ?2 OR mtime_ns != ?3)",
        params![path, size, mtime_ns],
    )?;
    transaction.execute(
        "INSERT INTO files(
            path, size, mtime_ns, width, height, has_exif, ext,
            dhash64, dhash256, gray256, full_hash
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(path, size, mtime_ns) DO UPDATE SET
            width = excluded.width,
            height = excluded.height,
            has_exif = excluded.has_exif,
            ext = excluded.ext,
            dhash64 = excluded.dhash64,
            dhash256 = excluded.dhash256,
            gray256 = excluded.gray256,
            full_hash = excluded.full_hash",
        params![
            path,
            size,
            mtime_ns,
            entry.decoded.width,
            entry.decoded.height,
            entry.decoded.has_exif,
            entry.ext,
            hash64,
            hash256.as_slice(),
            gray,
            entry.full_hash.as_ref().map(|hash| hash.as_slice())
        ],
    )?;
    transaction.execute("DELETE FROM skipped WHERE path = ?1", params![path])?;
    Ok(())
}

fn read_meta(connection: &Connection, key: &str) -> Result<Option<String>, CacheError> {
    Ok(connection
        .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

fn set_meta(connection: &Connection, key: &str, value: &str) -> Result<(), CacheError> {
    connection.execute(
        "INSERT INTO meta(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn system_time_to_ns(time: SystemTime) -> Result<i64, CacheError> {
    let nanoseconds = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => {
            i128::from(duration.as_secs()) * 1_000_000_000 + i128::from(duration.subsec_nanos())
        }
        Err(error) => {
            let duration = error.duration();
            -(i128::from(duration.as_secs()) * 1_000_000_000 + i128::from(duration.subsec_nanos()))
        }
    };
    i64::try_from(nanoseconds).map_err(|_| CacheError::TimestampOutOfRange)
}

#[cfg(unix)]
fn encode_path(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(windows)]
fn encode_path(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(not(any(unix, windows)))]
fn encode_path(path: &Path) -> Vec<u8> {
    path.as_os_str().to_string_lossy().as_bytes().to_vec()
}

#[cfg(unix)]
fn decode_path(bytes: &[u8]) -> Result<PathBuf, CacheError> {
    use std::os::unix::ffi::OsStringExt;
    Ok(PathBuf::from(OsString::from_vec(bytes.to_vec())))
}

#[cfg(windows)]
fn decode_path(bytes: &[u8]) -> Result<PathBuf, CacheError> {
    use std::os::windows::ffi::OsStringExt;
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    if !bytes.len().is_multiple_of(2) {
        return Err(CacheError::Corrupt(
            "đường dẫn Windows có số byte lẻ".to_owned(),
        ));
    }
    Ok(PathBuf::from(OsString::from_wide(&words)))
}

#[cfg(not(any(unix, windows)))]
fn decode_path(bytes: &[u8]) -> Result<PathBuf, CacheError> {
    let path = std::str::from_utf8(bytes)
        .map_err(|error| CacheError::Corrupt(format!("đường dẫn không phải UTF-8: {error}")))?;
    Ok(PathBuf::from(std::ffi::OsStr::new(path)))
}

fn escape_line(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn input(path: PathBuf, size: u64, mtime: SystemTime, value: u8) -> CacheInput {
        let mut gray = Box::new([value; GRAY_PIXELS]);
        gray[0] = 255 - value;
        CacheInput::new(
            path,
            size,
            mtime,
            "png".to_owned(),
            Decoded {
                width: 640,
                height: 480,
                orientation: 1,
                has_exif: true,
                gray256: gray,
            },
        )
        .with_full_hash([value; 32])
    }

    #[test]
    fn stores_and_loads_every_decode_field_and_hash() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("cache.db");
        let image_path = dir.path().join("ảnh ' & \"copy\".png");
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let entry = input(image_path.clone(), 42, mtime, 17);
        let expected_hash64 = dhash64(&entry.decoded.gray256);
        let expected_hash256 = dhash256(&entry.decoded.gray256);
        let expected_gray = entry.decoded.gray256.clone();

        let mut cache = Cache::open(&db_path).unwrap();
        cache.store_batch(&[entry]).unwrap();
        let cached = cache.get(&image_path, 42, mtime).unwrap().unwrap();

        assert_eq!(cached.info.id, FileId(1));
        assert_eq!(cached.info.path, image_path);
        assert_eq!((cached.info.width, cached.info.height), (640, 480));
        assert!(cached.info.has_exif);
        assert_eq!(cached.info.mtime, mtime);
        assert_eq!(cached.dhash64, expected_hash64);
        assert_eq!(cached.dhash256, expected_hash256);
        assert_eq!(cached.gray256, expected_gray);
        assert_eq!(cached.full_hash, Some([17; 32]));
        assert!(cache.get(&cached.info.path, 43, mtime).unwrap().is_none());
        assert!(
            cache
                .get(&cached.info.path, 42, mtime + Duration::from_secs(1))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn hash_version_change_invalidates_cached_decode_and_hash_data() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("cache.db");
        let path = dir.path().join("image.png");
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let mut cache = Cache::open(&db_path).unwrap();
        cache
            .store_batch(&[input(path.clone(), 5, mtime, 9)])
            .unwrap();
        cache
            .connection
            .execute(
                "UPDATE meta SET value = ?1 WHERE key = 'hash_version'",
                [HASH_VERSION.saturating_sub(1).to_string()],
            )
            .unwrap();
        drop(cache);

        let cache = Cache::open(&db_path).unwrap();
        assert!(cache.get(&path, 5, mtime).unwrap().is_none());
        assert_eq!(
            read_meta(&cache.connection, "hash_version").unwrap(),
            Some(HASH_VERSION.to_string())
        );
    }

    #[test]
    fn schema_version_is_checked_and_older_schema_is_reinitialized() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("cache.db");
        let cache = Cache::open(&db_path).unwrap();
        assert_eq!(cache.schema_version().unwrap(), SCHEMA_VERSION);
        cache
            .connection
            .execute(
                "UPDATE meta SET value = '0' WHERE key = 'schema_version'",
                [],
            )
            .unwrap();
        drop(cache);
        assert_eq!(
            Cache::open(&db_path).unwrap().schema_version().unwrap(),
            SCHEMA_VERSION
        );

        let connection = Connection::open(&db_path).unwrap();
        connection
            .execute(
                "UPDATE meta SET value = '999' WHERE key = 'schema_version'",
                [],
            )
            .unwrap();
        drop(connection);
        assert!(matches!(
            Cache::open(&db_path),
            Err(CacheError::NewerSchema { found: 999, .. })
        ));
    }

    #[test]
    fn failed_batch_rolls_back_prior_rows_in_the_same_transaction() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("cache.db");
        let first = dir.path().join("first.png");
        let second = dir.path().join("second.png");
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let mut cache = Cache::open(&db_path).unwrap();

        let result = cache.store_batch(&[
            input(first.clone(), 1, mtime, 1),
            input(second.clone(), u64::MAX, mtime, 2),
        ]);

        assert!(matches!(result, Err(CacheError::SizeOutOfRange)));
        assert!(cache.get(&first, 1, mtime).unwrap().is_none());
        assert!(cache.get(&second, 1, mtime).unwrap().is_none());
    }

    #[test]
    fn batched_store_keeps_committed_batches_when_a_later_batch_fails() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("cache.db");
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let mut entries = (0..DEFAULT_BATCH_SIZE)
            .map(|index| {
                input(
                    dir.path().join(format!("image-{index}.png")),
                    1,
                    mtime,
                    index as u8,
                )
            })
            .collect::<Vec<_>>();
        let invalid_path = dir.path().join("invalid.png");
        entries.push(input(
            invalid_path.clone(),
            u64::MAX,
            mtime,
            DEFAULT_BATCH_SIZE as u8,
        ));
        let first_path = entries[0].path.clone();
        let last_committed_path = entries[DEFAULT_BATCH_SIZE - 1].path.clone();
        let mut cache = Cache::open(db_path).unwrap();

        assert!(matches!(
            cache.store_batched(&entries),
            Err(CacheError::SizeOutOfRange)
        ));
        assert!(cache.get(&first_path, 1, mtime).unwrap().is_some());
        assert!(cache.get(&last_committed_path, 1, mtime).unwrap().is_some());
        assert!(cache.get(&invalid_path, 1, mtime).unwrap().is_none());
    }

    #[test]
    fn skipped_records_are_persisted_and_exported_escaped() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("cache.db");
        let skipped_path = dir.path().join("skipped\nfile.png");
        let output = dir.path().join("skipped.txt");
        let mut cache = Cache::open(&db_path).unwrap();
        cache.record_skipped(&skipped_path, "bad\timage\n").unwrap();
        cache.write_skipped_txt(&output).unwrap();

        assert_eq!(
            cache.skipped().unwrap(),
            vec![SkippedFile {
                path: skipped_path.clone(),
                reason: "bad\timage\n".to_owned()
            }]
        );
        assert_eq!(
            std::fs::read_to_string(output).unwrap(),
            format!(
                "{}\tbad\\timage\\n\n",
                escape_line(&skipped_path.to_string_lossy())
            )
        );
    }

    #[test]
    fn shared_cache_commits_full_batches_and_flush_commits_the_rest() {
        let dir = tempdir().unwrap();
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let shared = SharedCache::open(dir.path().join("cache.db")).unwrap();
        let path_of = |index: usize| dir.path().join(format!("image-{index}.png"));
        for index in 0..=DEFAULT_BATCH_SIZE {
            shared.put(input(path_of(index), 1, mtime, index as u8));
        }

        assert!(shared.get(&path_of(0), 1, mtime).is_some());
        assert!(
            shared.get(&path_of(DEFAULT_BATCH_SIZE), 1, mtime).is_none(),
            "the entry after the last full batch is still buffered"
        );
        shared.flush();
        assert!(shared.get(&path_of(DEFAULT_BATCH_SIZE), 1, mtime).is_some());
        assert!(shared.warnings().is_empty());
    }

    #[test]
    fn shared_cache_keeps_good_entries_when_one_entry_cannot_be_stored() {
        let dir = tempdir().unwrap();
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let shared = SharedCache::open(dir.path().join("cache.db")).unwrap();
        let good_a = dir.path().join("a.png");
        let bad = dir.path().join("bad.png");
        let good_b = dir.path().join("b.png");
        shared.put(input(good_a.clone(), 1, mtime, 1));
        shared.put(input(bad, u64::MAX, mtime, 2));
        shared.put(input(good_b.clone(), 1, mtime, 3));
        shared.flush();

        assert!(shared.get(&good_a, 1, mtime).is_some());
        assert!(shared.get(&good_b, 1, mtime).is_some());
        let warnings = shared.warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("not saved: 1"), "{warnings:?}");

        let later = dir.path().join("later.png");
        shared.put(input(later.clone(), 1, mtime, 4));
        shared.flush();
        assert!(
            shared.get(&later, 1, mtime).is_some(),
            "an unsavable entry does not stop later writes"
        );
    }

    #[test]
    fn shared_cache_reports_a_corrupt_row_as_a_miss_and_heals_it_on_rewrite() {
        let dir = tempdir().unwrap();
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let path = dir.path().join("image.png");
        let shared = SharedCache::open(dir.path().join("cache.db")).unwrap();
        shared.put(input(path.clone(), 1, mtime, 5));
        shared.flush();
        shared
            .lock()
            .cache
            .connection
            .execute("UPDATE files SET gray256 = x'00'", [])
            .unwrap();

        assert!(shared.get(&path, 1, mtime).is_none());
        let warnings = shared.warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("lookups failed"), "{warnings:?}");

        shared.put(input(path.clone(), 1, mtime, 5));
        shared.flush();
        assert!(shared.get(&path, 1, mtime).is_some());
    }

    #[test]
    fn shared_cache_open_fails_for_an_unusable_path() {
        let dir = tempdir().unwrap();
        assert!(SharedCache::open(dir.path()).is_err());
    }

    #[test]
    fn database_uses_wal_mode() {
        let dir = tempdir().unwrap();
        let cache = Cache::open(dir.path().join("cache.db")).unwrap();
        let mode: String = cache
            .connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");
    }
}
