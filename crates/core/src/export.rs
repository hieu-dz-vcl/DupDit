//! CSV export for completed duplicate scan groups.

use std::collections::HashMap;
use std::io::{self, Write};

use crate::types::{FileId, FileInfo, Group, MatchKind};

const HEADER: &str = "group_id,rank,path,width,height,size_bytes,has_exif,match";

/// Writes duplicate groups in the stable column order required by SPEC §6.
///
/// Each group member becomes one CSV row. Rank 1 is the reference image.
/// The function never opens or modifies source files; callers supply metadata
/// collected during the read-only scan.
pub fn write_groups_csv<W: Write>(
    mut writer: W,
    groups: &[Group],
    files: &HashMap<FileId, FileInfo>,
) -> io::Result<()> {
    writeln!(writer, "{HEADER}")?;

    for group in groups {
        for (rank, member) in group.members.iter().enumerate() {
            let info = files.get(&member.file).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("thiếu metadata cho file id {}", member.file.0),
                )
            })?;
            let match_kind = match member.kind {
                MatchKind::Reference => "reference",
                MatchKind::Exact => "exact",
                MatchKind::SamePixels => "same_pixels",
                MatchKind::Near => "near",
            };

            write!(writer, "{},{}", group.id.0, rank + 1)?;
            writer.write_all(b",")?;
            write_csv_field(&mut writer, &info.path.to_string_lossy())?;
            writeln!(
                writer,
                ",{},{},{},{},{}",
                info.width, info.height, info.size, info.has_exif, match_kind
            )?;
        }
    }

    Ok(())
}

fn write_csv_field<W: Write>(writer: &mut W, value: &str) -> io::Result<()> {
    let needs_quotes = value
        .chars()
        .any(|ch| matches!(ch, ',' | '"' | '\n' | '\r'));
    if !needs_quotes {
        return writer.write_all(value.as_bytes());
    }

    writer.write_all(b"\"")?;
    for ch in value.chars() {
        if ch == '"' {
            writer.write_all(b"\"\"")?;
        } else {
            let mut encoded = [0u8; 4];
            writer.write_all(ch.encode_utf8(&mut encoded).as_bytes())?;
        }
    }
    writer.write_all(b"\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use crate::types::{GroupId, Member};

    #[test]
    fn exports_spec_columns_and_quotes_special_paths() {
        let reference = FileInfo {
            id: FileId(1),
            path: PathBuf::from("ảnh, \"gốc\".png"),
            size: 12_345,
            mtime: std::time::UNIX_EPOCH,
            width: 2000,
            height: 1500,
            has_exif: true,
            ext: "png".to_owned(),
        };
        let duplicate = FileInfo {
            id: FileId(2),
            path: PathBuf::from("bản sao\nảnh.jpg"),
            size: 6789,
            width: 1000,
            height: 750,
            has_exif: false,
            ..reference.clone()
        };
        let files = HashMap::from([(reference.id, reference), (duplicate.id, duplicate)]);
        let groups = [Group {
            id: GroupId(7),
            members: vec![
                Member {
                    file: FileId(1),
                    kind: MatchKind::Reference,
                    dist64: None,
                },
                Member {
                    file: FileId(2),
                    kind: MatchKind::Near,
                    dist64: Some(3),
                },
            ],
        }];

        let mut csv = Vec::new();
        write_groups_csv(&mut csv, &groups, &files).unwrap();
        let csv = String::from_utf8(csv).unwrap();

        assert!(csv.starts_with(HEADER));
        assert!(csv.contains("7,1,\"ảnh, \"\"gốc\"\".png\",2000,1500,12345,true,reference"));
        assert!(csv.contains("7,2,\"bản sao\nảnh.jpg\",1000,750,6789,false,near"));
    }

    #[test]
    fn fails_instead_of_silently_dropping_missing_metadata() {
        let groups = [Group {
            id: GroupId(1),
            members: vec![Member {
                file: FileId(99),
                kind: MatchKind::Reference,
                dist64: None,
            }],
        }];
        let mut csv = Vec::new();
        let error = write_groups_csv(&mut csv, &groups, &HashMap::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
