//! Windows path rewriting on UTF-16 code units.
//!
//! Pure functions with no OS calls, so they are unit tested on every host. They
//! never go through a lossy string: NTFS names may hold unpaired surrogates, and
//! a replaced character could name a different file.

/// Paths at least this long get the `\\?\` prefix for Rust/Win32 file APIs.
pub(crate) const LONG_PATH_THRESHOLD: usize = 240;
/// Windows shell APIs accept fewer UTF-16 units than this (the NUL takes one).
pub(crate) const MAX_PATH: usize = 260;

const BACKSLASH: u16 = b'\\' as u16;
const SLASH: u16 = b'/' as u16;
const VERBATIM: [u16; 4] = [BACKSLASH, BACKSLASH, b'?' as u16, BACKSLASH];
const VERBATIM_UNC: [u16; 8] = [
    BACKSLASH,
    BACKSLASH,
    b'?' as u16,
    BACKSLASH,
    b'U' as u16,
    b'N' as u16,
    b'C' as u16,
    BACKSLASH,
];
const DEVICE: [u16; 4] = [BACKSLASH, BACKSLASH, b'.' as u16, BACKSLASH];
const UNC: [u16; 2] = [BACKSLASH, BACKSLASH];

/// True for `X:\...`.
pub(crate) fn is_drive_absolute(path: &[u16]) -> bool {
    matches!(path, [letter, colon, BACKSLASH, ..]
        if u8::try_from(*letter).is_ok_and(|byte| byte.is_ascii_alphabetic())
            && *colon == u16::from(b':'))
}

/// True when a component ends in a dot or a space (this includes `.` and `..`).
/// Win32 rewrites such names unless the path is verbatim.
fn has_rewritten_component(path: &[u16]) -> bool {
    path.split(|&unit| unit == BACKSLASH).any(|component| {
        component
            .last()
            .is_some_and(|&unit| unit == u16::from(b'.') || unit == u16::from(b' '))
    })
}

fn with_backslashes(path: &[u16]) -> Vec<u16> {
    path.iter()
        .map(|&unit| if unit == SLASH { BACKSLASH } else { unit })
        .collect()
}

/// Adds the extended-length prefix to long absolute paths.
pub(crate) fn extended_length(path: &[u16]) -> Vec<u16> {
    if path.starts_with(&VERBATIM) {
        return path.to_vec();
    }
    let wide = with_backslashes(path);
    if wide.len() < LONG_PATH_THRESHOLD
        || wide.starts_with(&VERBATIM)
        || wide.starts_with(&DEVICE)
        || has_rewritten_component(&wide)
    {
        return wide;
    }
    if let Some(rest) = wide.strip_prefix(&UNC) {
        return [&VERBATIM_UNC[..], rest].concat();
    }
    if is_drive_absolute(&wide) {
        return [&VERBATIM[..], &wide].concat();
    }
    wide
}

/// The form of `path` that shell APIs understand, without a NUL terminator.
///
/// `SHFileOperationW` fails on `\\?\` paths, and `fs::canonicalize` (so every
/// scanned file) returns exactly those. Anything that cannot be expressed as a
/// plain path to the same file is rejected.
pub(crate) fn shell_path(path: &[u16]) -> Result<Vec<u16>, &'static str> {
    if path.contains(&0) {
        return Err("contains a NUL character");
    }
    let wide = if let Some(rest) = path.strip_prefix(&VERBATIM_UNC) {
        [&UNC[..], rest].concat()
    } else if let Some(rest) = path.strip_prefix(&VERBATIM) {
        if !is_drive_absolute(rest) {
            return Err("is a volume or device path");
        }
        rest.to_vec()
    } else {
        with_backslashes(path)
    };
    if wide.starts_with(&VERBATIM) || wide.starts_with(&DEVICE) {
        return Err("is a volume or device path");
    }
    if !is_drive_absolute(&wide) && !wide.starts_with(&UNC) {
        return Err("is not a full path");
    }
    if wide.len() >= MAX_PATH {
        return Err("is longer than the 259 characters Windows shell APIs accept");
    }
    if wide
        .iter()
        .any(|&unit| unit == u16::from(b'*') || unit == u16::from(b'?'))
    {
        return Err("contains a wildcard character");
    }
    if has_rewritten_component(&wide) {
        return Err("has a name ending in a dot or space, which Windows would rewrite");
    }
    Ok(wide)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn shell(text: &str) -> Result<String, &'static str> {
        shell_path(&wide(text)).map(|path| String::from_utf16(&path).unwrap())
    }

    fn extended(text: &str) -> String {
        String::from_utf16(&extended_length(&wide(text))).unwrap()
    }

    #[test]
    fn verbatim_paths_from_canonicalize_become_plain_shell_paths() {
        assert_eq!(
            shell(r"\\?\C:\Ảnh đẹp\a & b (1).jpg").unwrap(),
            r"C:\Ảnh đẹp\a & b (1).jpg"
        );
        assert_eq!(
            shell(r"\\?\UNC\server\share\a.jpg").unwrap(),
            r"\\server\share\a.jpg"
        );
        assert_eq!(shell("C:/Photos/a.jpg").unwrap(), r"C:\Photos\a.jpg");
    }

    #[test]
    fn shell_paths_that_could_name_something_else_are_rejected() {
        for path in [
            r"a.jpg",
            r"C:a.jpg",
            r"\a.jpg",
            r"\\.\PhysicalDrive0",
            r"\\?\Volume{01234567}\a.jpg",
            r"C:\Photos\*.jpg",
            r"C:\Photos\a?.jpg",
            r"\\?\C:\Photos\a.jpg.",
            r"\\?\C:\Photos \a.jpg",
            r"C:\Photos\..\a.jpg",
            "C:\\a\0b.jpg",
        ] {
            assert!(shell(path).is_err(), "accepted {path:?}");
        }
    }

    #[test]
    fn shell_paths_are_limited_to_max_path_utf16_units() {
        // "ả" is three UTF-8 bytes but one UTF-16 unit.
        let at_limit = format!(r"C:\{}", "ả".repeat(MAX_PATH - 4));
        assert!(shell(&at_limit).is_ok());
        assert!(shell(&format!("{at_limit}ả")).is_err());
    }

    #[test]
    fn unpaired_surrogates_survive_unchanged() {
        let mut path = wide(r"\\?\C:\a");
        path.push(0xD800);
        assert_eq!(shell_path(&path).unwrap().last(), Some(&0xD800));
        assert_eq!(extended_length(&path), path);
    }

    #[test]
    fn only_long_absolute_paths_are_prefixed() {
        let name = "a".repeat(LONG_PATH_THRESHOLD);
        assert_eq!(
            extended(&format!("C:/Photos/{name}.jpg")),
            format!(r"\\?\C:\Photos\{name}.jpg")
        );
        assert_eq!(
            extended(&format!(r"\\server\share\{name}.jpg")),
            format!(r"\\?\UNC\server\share\{name}.jpg")
        );
        assert_eq!(extended(r"\\?\C:\Photos\img.jpg"), r"\\?\C:\Photos\img.jpg");
        assert_eq!(extended("C:/Photos/img.jpg"), r"C:\Photos\img.jpg");
        // A verbatim prefix would stop `..` from being resolved.
        let dotted = format!(r"C:\Photos\..\{name}.jpg");
        assert_eq!(extended(&dotted), dotted);
        let device = format!(r"\\.\{name}");
        assert_eq!(extended(&device), device);
        assert_eq!(extended(&name), name);
    }
}
