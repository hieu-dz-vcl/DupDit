// All Win32 FFI of the crate lives in this module.
#![allow(unsafe_code)]

use std::ffi::{OsString, c_void};
use std::fs::{self, Metadata};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr;

use super::win_path::{extended_length, is_drive_absolute, shell_path};
use super::{Platform, PlatformError};

/// Windows `FILE_ATTRIBUTE_REPARSE_POINT` flag (covers symlinks and directory junctions).
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

const FO_DELETE: u32 = 0x0003;
const FOF_SILENT: u16 = 0x0004;
const FOF_NOCONFIRMATION: u16 = 0x0010;
const FOF_ALLOWUNDO: u16 = 0x0040;
const FOF_NOERRORUI: u16 = 0x0400;
/// Warn instead of letting `FOF_NOCONFIRMATION` approve a permanent delete.
const FOF_WANTNUKEWARNING: u16 = 0x4000;
const SW_SHOWNORMAL: i32 = 1;
const DRIVE_FIXED: u32 = 3;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const COINIT_DISABLE_OLE1DDE: u32 = 0x4;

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

// SAFETY: the signatures below mirror the Win32 declarations of these functions.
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

// SAFETY: as above.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDriveTypeW(lp_root_path_name: *const u16) -> u32;
}

// SAFETY: as above.
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
    fn CoUninitialize();
}

/// Keeps COM initialized on this thread while a shell call runs.
struct ComGuard {
    owned: bool,
}

impl ComGuard {
    fn new() -> Self {
        // SAFETY: the reserved pointer must be null; no other preconditions.
        let hr = unsafe {
            CoInitializeEx(
                ptr::null_mut(),
                COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
            )
        };
        // A failure means the thread already uses another concurrency model: COM is
        // usable and there is nothing to balance.
        Self { owned: hr >= 0 }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: balances the successful `CoInitializeEx` on this same thread.
            unsafe { CoUninitialize() }
        }
    }
}

struct PidlGuard(*mut c_void);

impl Drop for PidlGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was returned by `ILCreateFromPathW` and has not been freed.
            unsafe { ILFree(self.0) }
        }
    }
}

fn wide_of(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().collect()
}

/// NUL-terminated shell form of `path`.
fn shell_wide(path: &Path) -> Result<Vec<u16>, PlatformError> {
    let mut wide = shell_path(&wide_of(path))
        .map_err(|reason| PlatformError::Other(format!("path '{}' {reason}", path.display())))?;
    wide.push(0);
    Ok(wide)
}

/// Only local fixed drives are known to have a Recycle Bin. Network and most
/// removable drives delete permanently, which this operation must never do.
fn require_fixed_drive(path: &Path, wide: &[u16]) -> Result<(), PlatformError> {
    if is_drive_absolute(wide) {
        let root = [wide[0], wide[1], wide[2], 0];
        // SAFETY: `root` is a NUL-terminated drive root such as `C:\`.
        if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED {
            return Ok(());
        }
    }
    Err(PlatformError::Other(format!(
        "'{}' is not on a local fixed drive, so it cannot go to the Recycle Bin",
        path.display()
    )))
}

/// Windows implementation of [`Platform`].
///
/// `supports_trash()` stays at the default `false`, so the product never calls
/// [`Platform::trash`]: its behaviour when Windows cannot recycle a file (Recycle
/// Bin disabled, file larger than its quota) has not been checked on a real machine.
#[derive(Debug, Default)]
pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn is_ssd(&self, _path: &Path) -> Option<bool> {
        // TODO(M1f): query IOCTL_STORAGE_QUERY_PROPERTY (seek penalty).
        None
    }

    fn trash(&self, path: &Path) -> Result<(), PlatformError> {
        // A directory here would recycle the whole tree.
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(PlatformError::Other(format!(
                "'{}' is not a regular file",
                path.display()
            )));
        }
        let mut from = shell_wide(path)?;
        require_fixed_drive(path, &from)?;
        // `pFrom` is a list: it ends with a second NUL.
        from.push(0);

        let mut op = ShFileOpStructW {
            hwnd: ptr::null_mut(),
            w_func: FO_DELETE,
            p_from: from.as_ptr(),
            p_to: ptr::null(),
            f_flags: FOF_ALLOWUNDO
                | FOF_NOCONFIRMATION
                | FOF_WANTNUKEWARNING
                | FOF_NOERRORUI
                | FOF_SILENT,
            f_any_operations_aborted: 0,
            h_name_mappings: ptr::null_mut(),
            lpsz_progress_title: ptr::null(),
        };

        // SAFETY: `from` is a double-NUL-terminated UTF-16 buffer that outlives the
        // call and `op` is fully initialized for `FO_DELETE`.
        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc != 0 {
            return Err(PlatformError::Other(format!(
                "SHFileOperationW failed moving '{}' to Recycle Bin (code {rc:#x})",
                path.display()
            )));
        }
        // The call can return 0 although nothing was done.
        if op.f_any_operations_aborted != 0 || matches!(path.try_exists(), Ok(true)) {
            return Err(PlatformError::Other(format!(
                "Recycle Bin operation was aborted for '{}'",
                path.display()
            )));
        }
        Ok(())
    }

    fn reveal(&self, path: &Path) -> Result<(), PlatformError> {
        let wide = shell_wide(path)?;
        // `SHOpenFolderAndSelectItems` fails unless COM is initialized.
        let _com = ComGuard::new();

        // SAFETY: `wide` is NUL-terminated UTF-16 and valid for the duration of the call.
        let pidl = PidlGuard(unsafe { ILCreateFromPathW(wide.as_ptr()) });
        if pidl.0.is_null() {
            return Err(PlatformError::Other(format!(
                "ILCreateFromPathW failed for '{}'",
                path.display()
            )));
        }

        // SAFETY: `pidl.0` is a valid non-null ITEMIDLIST returned by `ILCreateFromPathW`.
        // With `cidl = 0` and a null `apidl` the parent folder opens with the item selected.
        let hr = unsafe { SHOpenFolderAndSelectItems(pidl.0, 0, ptr::null(), 0) };
        if hr < 0 {
            return Err(PlatformError::Other(format!(
                "SHOpenFolderAndSelectItems failed for '{}' (HRESULT {hr:#x})",
                path.display()
            )));
        }
        Ok(())
    }

    fn open(&self, path: &Path) -> Result<(), PlatformError> {
        let wide_path = shell_wide(path)?;
        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let _com = ComGuard::new();

        // SAFETY: `verb` and `wide_path` are NUL-terminated UTF-16 buffers.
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
        PathBuf::from(OsString::from_wide(&extended_length(&wide_of(path))))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn canonicalized_files_reach_the_shell_without_the_verbatim_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ảnh & (1).jpg");
        fs::write(&file, b"x").unwrap();
        let canonical = fs::canonicalize(&file).unwrap();
        assert!(canonical.to_string_lossy().starts_with(r"\\?\"));

        let shell = String::from_utf16(&shell_wide(&canonical).unwrap()).unwrap();
        assert!(!shell.starts_with(r"\\?\"), "{shell}");
        assert!(shell.ends_with("ảnh & (1).jpg\0"), "{shell}");
    }

    #[test]
    fn trash_refuses_a_directory() {
        let dir = tempfile::tempdir().unwrap();
        assert!(WindowsPlatform.trash(dir.path()).is_err());
        assert!(dir.path().exists());
    }

    /// True when some `$I` record in the drive's Recycle Bin mentions `name`.
    fn recycle_bin_records(drive_root: &Path, name: &str) -> bool {
        let needle: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let Ok(owners) = fs::read_dir(drive_root.join("$Recycle.Bin")) else {
            return false;
        };
        owners
            .flatten()
            .filter_map(|owner| fs::read_dir(owner.path()).ok())
            .flat_map(|entries| entries.flatten())
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("$I"))
            .filter_map(|entry| fs::read(entry.path()).ok())
            .any(|bytes| bytes.windows(needle.len()).any(|window| window == needle))
    }

    /// Puts one temporary file in the real Recycle Bin, so it only runs on request:
    /// `cargo test -p dupdit-core recycle_bin_ -- --ignored --nocapture`
    #[test]
    #[ignore = "writes to the real Recycle Bin"]
    fn recycle_bin_receives_a_canonicalized_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!("dupdit thử thùng rác & (1) {stamp}.jpg");
        let file = dir.path().join(&name);
        fs::write(&file, b"dupdit recycle bin check").unwrap();
        let canonical = fs::canonicalize(&file).unwrap();

        WindowsPlatform.trash(&canonical).unwrap();

        assert!(!file.exists());
        let shell = shell_wide(&canonical).unwrap();
        let drive_root = PathBuf::from(OsString::from_wide(&shell[..3]));
        assert!(
            recycle_bin_records(&drive_root, &name),
            "the file is gone but not in the Recycle Bin"
        );
        println!("Trong Thùng rác phải có: {name}");
    }

    /// Opens real windows, so it only runs on request:
    /// `cargo test -p dupdit-core manual_reveal_and_open -- --ignored --nocapture`
    #[test]
    #[ignore = "opens Explorer and the default image viewer"]
    fn manual_reveal_and_open() {
        let dir = tempfile::tempdir().unwrap().keep();
        let file = dir.join("ảnh thử & (1).png");
        dupdit_testkit::synth::save_png(&file, &dupdit_testkit::synth::generate_photo(640, 480, 1));
        let canonical = fs::canonicalize(&file).unwrap();

        WindowsPlatform.reveal(&canonical).unwrap();
        WindowsPlatform.open(&canonical).unwrap();
        println!("Thư mục thử (tự xóa sau khi xem): {}", dir.display());
    }
}
