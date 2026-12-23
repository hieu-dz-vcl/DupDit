use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::SystemTime;

use dupdit_core::cache::{Cache, CacheInput};
use dupdit_core::decode::{MemoryBudget, decode_file};
use tempfile::tempdir;

const CHILD_MODE: &str = "DUPDIT_CACHE_CRASH_CHILD";
const DB_PATH: &str = "DUPDIT_CACHE_DB";
const IMAGE_PATH: &str = "DUPDIT_CACHE_IMAGE";
const DECODE_COUNT: &str = "DUPDIT_DECODE_COUNT";

fn process_image(cache: &mut Cache, path: &PathBuf, mtime: SystemTime, count_path: &PathBuf) {
    let metadata = fs::metadata(path).unwrap();
    let size = metadata.len();
    if cache.get(path, size, mtime).unwrap().is_none() {
        let decoded = decode_file(path, &MemoryBudget::new(8 * 1024 * 1024)).unwrap();
        let mut count = fs::read_to_string(count_path).unwrap_or_default();
        count.push('1');
        fs::write(count_path, count).unwrap();
        let ext = path.extension().unwrap().to_string_lossy().into_owned();
        cache
            .store_batch(&[CacheInput::new(path.clone(), size, mtime, ext, decoded)])
            .unwrap();
    }
}

#[test]
fn abrupt_process_exit_keeps_committed_cache_and_resumes_without_decode() {
    if std::env::var_os(CHILD_MODE).is_some() {
        let db = PathBuf::from(std::env::var_os(DB_PATH).unwrap());
        let image = PathBuf::from(std::env::var_os(IMAGE_PATH).unwrap());
        let decode_count = PathBuf::from(std::env::var_os(DECODE_COUNT).unwrap());
        let mtime = fs::metadata(&image).unwrap().modified().unwrap();
        let mut cache = Cache::open(db).unwrap();
        process_image(&mut cache, &image, mtime, &decode_count);

        // Simulate abrupt termination: SQLite has committed the batch, but Rust
        // destructors and ordinary shutdown hooks do not run.
        std::process::exit(0);
    }

    let dir = tempdir().unwrap();
    let db = dir.path().join("cache.db");
    let image = dir.path().join("sample.png");
    let decode_count = dir.path().join("decode-count");
    save_sample(&image, 10, 64);

    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("abrupt_process_exit_keeps_committed_cache_and_resumes_without_decode")
        .arg("--nocapture")
        .env(CHILD_MODE, "1")
        .env(DB_PATH, &db)
        .env(IMAGE_PATH, &image)
        .env(DECODE_COUNT, &decode_count)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(fs::read_to_string(&decode_count).unwrap(), "1");

    let mtime = fs::metadata(&image).unwrap().modified().unwrap();
    let mut cache = Cache::open(&db).unwrap();
    process_image(&mut cache, &image, mtime, &decode_count);
    assert_eq!(
        cache
            .get(&image, fs::metadata(&image).unwrap().len(), mtime)
            .unwrap()
            .unwrap()
            .info
            .width,
        64
    );
    assert_eq!(fs::read_to_string(&decode_count).unwrap(), "1");

    save_sample(&image, 11, 65);
    let changed_mtime = fs::metadata(&image).unwrap().modified().unwrap();
    process_image(&mut cache, &image, changed_mtime, &decode_count);
    assert_eq!(fs::read_to_string(&decode_count).unwrap(), "11");
}

fn save_sample(path: &std::path::Path, value: u8, width: u32) {
    let image = image::GrayImage::from_fn(width, 64, |x, y| {
        image::Luma([value.wrapping_add((x ^ y) as u8)])
    });
    image.save(path).unwrap();
}
