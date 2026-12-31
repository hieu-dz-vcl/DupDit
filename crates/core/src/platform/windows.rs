use std::ffi::OsStr;
use std::ffi::c_void;
use std::fs::{self, Metadata};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr;

use super::{Platform, PlatformError};

/// Windows `FILE_ATTRIBUTE_REPARSE_POINT` flag (covers symlinks and directory junctions).
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// Threshold above which absolute Windows paths are prefixed with `\\?\`.
const LONG_PATH_THRESHOLD: usize = 240;

const FO_DELETE: u32 = 0x0003;
const FOF_SILENT: u16 = 0x0004;
const FOF_NOCONFIRMATION: u16 = 0x0010;
const FOF_ALLOWUNDO: u16 = 0x0040;
const FOF_NOERRORUI: u16 = 0x0400;
const SW_SHOWNORMAL: i32 = 1;

#[cfg_attr(target_pointer_width = "64", repr(C))]
#[cfg_attr(target_pointer_width = "32", repr(C, packed(1)))]
struct ShFileOpStructW {
    hwnd: *mut c_void,
    w_func: u32,
    p_from: *const u16,
    p_to: *const u16,
    f_flags: u16,
    f_any_operations_aborted: i32,
    h_name_mappings: *mut c_void,
    lpsz_progress_title: *const u16,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHFileOperationW(lp_file_op: *mut ShFileOpStructW) -> i32;
    fn ILCreateFromPathW(psz_path: *const u16) -> *mut c_void;
    fn ILFree(pidl: *mut c_void);
    fn SHOpenFolderAndSelectItems(
        pidl_folder: *const c_void,
        cidl: u32,
        apidl: *const *const c_void,
        dw_flags: u32,
    ) -> i32;
    fn ShellExecuteW(
        hwnd: *mut c_void,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> isize;
}

struct PidlGuard(*mut c_void);

impl Drop for PidlGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was returned by `ILCreateFromPathW` and has not been freed.
            unsafe {
                ILFree(self.0);
            }
        }
    }
}

fn to_wide_null(value: &OsStr, label: &str) -> Result<Vec<u16>, PlatformError> {
    let wide: Vec<u16> = value.encode_wide().collect();
    if wide.contains(&0) {
        return Err(PlatformError::Other(format!(
            "{label} contains an unexpected NUL character"
        )));
    }
    let mut out = Vec::with_capacity(wide.len() + 1);
    out.extend_from_slice(&wide);
    out.push(0);
    Ok(out)
}

fn to_wide_double_null(value: &OsStr, label: &str) -> Result<Vec<u16>, PlatformError> {
    let mut out = to_wide_null(value, label)?;
    out.push(0);
    Ok(out)
}

/// Normalizes a Windows path for extended-length (`\\?\`) access when needed.
fn normalize_windows_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\?\") {
        return path.to_path_buf();
    }

    let backslash_normalized = raw.replace('/', r"\");
    if let Some(rest) = backslash_normalized.strip_prefix(r"\\") {
        if backslash_normalized.len() >= LONG_PATH_THRESHOLD {
            return PathBuf::from(format!(r"\\?\UNC\{rest}"));
        }
        return PathBuf::from(backslash_normalized);
    }

    let bytes = backslash_normalized.as_bytes();
    let is_drive_abs = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'\\';

    if is_drive_abs && backslash_normalized.len() >= LONG_PATH_THRESHOLD {
        return PathBuf::from(format!(r"\\?\{backslash_normalized}"));
    }

    PathBuf::from(backslash_normalized)
}

/// Windows implementation of [`Platform`].
///
/// NOTE: `supports_trash()` intentionally stays at the default `false` on this
/// branch until review and Windows CI verify Recycle Bin behavior.
#[derive(Debug, Default)]
pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn is_ssd(&self, _path: &Path) -> Option<bool> {
        // TODO(M1f): query IOCTL_STORAGE_QUERY_PROPERTY (seek penalty).
        None
    }

    #[allow(unsafe_code)]
    fn trash(&self, path: &Path) -> Result<(), PlatformError> {
        let normalized = normalize_windows_path(path);
        fs::symlink_metadata(&normalized).map_err(PlatformError::Io)?;
        let from = to_wide_double_null(normalized.as_os_str(), "path")?;

        let mut op = ShFileOpStructW {
            hwnd: ptr::null_mut(),
            w_func: FO_DELETE,
            p_from: from.as_ptr(),
            p_to: ptr::null(),
            f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT,
            f_any_operations_aborted: 0,
            h_name_mappings: ptr::null_mut(),
            lpsz_progress_title: ptr::null(),
        };

        // SAFETY: `from` is a valid double-null-terminated UTF-16 buffer that outlives this call,
        // and `op` is initialized for `FO_DELETE` with `FOF_ALLOWUNDO` (never falls back to delete).
        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc != 0 {
            return Err(PlatformError::Other(format!(
                "SHFileOperationW failed moving '{}' to Recycle Bin (code {rc:#x})",
                path.display()
            )));
        }
        if op.f_any_operations_aborted != 0 {
            return Err(PlatformError::Other(format!(
                "Recycle Bin operation was aborted for '{}'",
                path.display()
            )));
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        let normalized = normalize_windows_path(path);
        let wide = to_wide_null(normalized.as_os_str(), "path")?;

        // SAFETY: `wide` is null-terminated UTF-16 and valid for the duration of the call.
        let pidl = PidlGuard(unsafe { ILCreateFromPathW(wide.as_ptr()) });
        if pidl.0.is_null() {
            return Err(PlatformError::Other(format!(
                "ILCreateFromPathW failed for '{}'",
                path.display()
            )));
        }

        // SAFETY: `pidl.0` is a valid non-null ITEMIDLIST returned by `ILCreateFromPathW`.
        // Passing `cidl = 0` and null `apidl` opens the parent folder and selects the item.
        let hr = unsafe { SHOpenFolderAndSelectItems(pidl.0, 0, ptr::null(), 0) };
        if hr < 0 {
            return Err(PlatformError::Other(format!(
                "SHOpenFolderAndSelectItems failed for '{}' (HRESULT {hr:#x})",
                path.display()
            )));
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    fn open(&self, path: &Path) -> Result<(), PlatformError> {
        let normalized = normalize_windows_path(path);
        let verb = to_wide_null(OsStr::new("open"), "verb")?;
        let wide_path = to_wide_null(normalized.as_os_str(), "path")?;

        // SAFETY: `verb` and `wide_path` are valid null-terminated UTF-16 buffers.
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                wide_path.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result <= 32 {
            return Err(PlatformError::Other(format!(
                "ShellExecuteW failed to open '{}' (code {result})",
                path.display()
            )));
        }
        Ok(())
    }

    fn is_reparse_point(&self, metadata: &Metadata) -> bool {
        metadata.file_type().is_symlink()
            || (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }

    fn normalize_path(&self, path: &Path) -> PathBuf {
        normalize_windows_path(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_keeps_existing_extended_prefix() {
        let p = Path::new(r"\\?\C:\Photos\img.jpg");
        assert_eq!(normalize_windows_path(p), p);
    }

    #[test]
    fn normalize_prefixes_long_drive_paths() {
        let long_name = "a".repeat(LONG_PATH_THRESHOLD);
        let input = PathBuf::from(format!(r"C:/Photos/{long_name}.jpg"));
        let normalized = normalize_windows_path(&input);
        let text = normalized.to_string_lossy();
        assert!(text.starts_with(r"\\?\C:\Photos\"));
        assert!(!text.contains('/'));
    }

    #[test]
    fn normalize_prefixes_long_unc_paths() {
        let long_name = "b".repeat(LONG_PATH_THRESHOLD);
        let input = PathBuf::from(format!(r"\\server\share\{long_name}.jpg"));
        let normalized = normalize_windows_path(&input);
        let text = normalized.to_string_lossy();
        assert!(text.starts_with(r"\\?\UNC\server\share\"));
    }

    #[test]
    fn reject_nul_in_wide_string() {
        let err = to_wide_null(OsStr::new("bad\0path"), "path").unwrap_err();
        assert!(err.to_string().contains("NUL"));
    }
}
