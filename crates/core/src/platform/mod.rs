use std::path::Path;

pub trait Platform: Send + Sync {
    fn is_ssd(&self) -> bool;
    fn trash(&self, path: &Path) -> std::io::Result<()>;
    fn reveal(&self, path: &Path) -> std::io::Result<()>;
    fn open(&self, path: &Path) -> std::io::Result<()>;
}

mod stub;
pub use stub::StubPlatform;
