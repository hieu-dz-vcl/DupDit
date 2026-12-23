use super::Platform;
use std::path::Path;

#[derive(Debug, Default)]
pub struct StubPlatform;

impl Platform for StubPlatform {
    fn is_ssd(&self) -> bool {
        false
    }

    fn trash(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Thùng rác chưa được hỗ trợ trên nền tảng này",
        ))
    }

    fn reveal(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Reveal chưa được hỗ trợ trên nền tảng này",
        ))
    }

    fn open(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Open chưa được hỗ trợ trên nền tảng này",
        ))
    }
}
