/// Minimal EXIF APP1 injector for JPEG test fixtures.
///
/// Builds a valid little-endian TIFF payload with IFD0 (`Make`, `Model`,
/// `Orientation`, `ExifIFDPointer`) and an Exif sub-IFD (`DateTimeOriginal`)
/// so tests can verify both Orientation handling and sub-IFD EXIF detection.
pub fn inject_exif_app1(
    jpeg_bytes: &[u8],
    orientation: Option<u16>,
    make: Option<&str>,
    date_time_original: Option<&str>,
) -> Vec<u8> {
    assert!(
        jpeg_bytes.len() >= 2 && jpeg_bytes[0] == 0xFF && jpeg_bytes[1] == 0xD8,
        "input must be a JPEG starting with SOI marker"
    );

    let payload = build_exif_tiff(orientation, make, date_time_original);
    let mut app1_data = Vec::with_capacity(6 + payload.len());
    app1_data.extend_from_slice(b"Exif\0\0");
    app1_data.extend_from_slice(&payload);

    let seg_len = u16::try_from(app1_data.len() + 2).expect("EXIF APP1 payload fits in u16");
    let mut out = Vec::with_capacity(jpeg_bytes.len() + 4 + app1_data.len());
    out.extend_from_slice(&jpeg_bytes[..2]); // SOI
    out.push(0xFF);
    out.push(0xE1); // APP1
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(&app1_data);
    out.extend_from_slice(&jpeg_bytes[2..]);
    out
}

/// Builds the bare little-endian TIFF payload (without the JPEG APP1 wrapper),
/// as stored in a PNG `eXIf` chunk.
pub fn build_exif_tiff(
    orientation: Option<u16>,
    make: Option<&str>,
    date_time_original: Option<&str>,
) -> Vec<u8> {
    // Little-endian TIFF header: "II", 42, IFD0 offset = 8.
    let mut buf = Vec::new();
    buf.extend_from_slice(b"II");
    buf.extend_from_slice(&42u16.to_le_bytes());
    buf.extend_from_slice(&8u32.to_le_bytes());

    let mut ifd0_count: u16 = 0;
    if make.is_some() {
        ifd0_count += 1;
    }
    if orientation.is_some() {
        ifd0_count += 1;
    }
    if date_time_original.is_some() {
        ifd0_count += 1; // ExifIFDPointer (0x8769)
    }

    // Reserve IFD0 table + next-IFD pointer (4 bytes).
    let ifd0_start = buf.len();
    let ifd0_size = 2 + usize::from(ifd0_count) * 12 + 4;
    buf.resize(ifd0_start + ifd0_size, 0);
    buf[ifd0_start..ifd0_start + 2].copy_from_slice(&ifd0_count.to_le_bytes());

    let mut entry_pos = ifd0_start + 2;

    // Tags must be written in ascending tag ID order:
    // 0x010F Make, 0x0112 Orientation, 0x8769 ExifIFDPointer.
    if let Some(make_str) = make {
        let mut bytes = make_str.as_bytes().to_vec();
        bytes.push(0);
        let offset = append_value(&mut buf, &bytes);
        write_entry(&mut buf, entry_pos, 0x010F, 2, bytes.len() as u32, &offset);
        entry_pos += 12;
    }

    if let Some(orient) = orientation {
        let mut val = [0u8; 4];
        val[..2].copy_from_slice(&orient.to_le_bytes());
        write_entry(&mut buf, entry_pos, 0x0112, 3, 1, &val);
        entry_pos += 12;
    }

    if let Some(dt_str) = date_time_original {
        // Align sub-IFD to even offset.
        if buf.len() % 2 != 0 {
            buf.push(0);
        }
        let sub_ifd_offset = buf.len() as u32;
        write_entry(
            &mut buf,
            entry_pos,
            0x8769,
            4,
            1,
            &sub_ifd_offset.to_le_bytes(),
        );

        let sub_start = buf.len();
        buf.resize(sub_start + 2 + 12 + 4, 0);
        buf[sub_start..sub_start + 2].copy_from_slice(&1u16.to_le_bytes());

        let mut dt_bytes = dt_str.as_bytes().to_vec();
        dt_bytes.push(0);
        let dt_offset = append_value(&mut buf, &dt_bytes);
        write_entry(
            &mut buf,
            sub_start + 2,
            0x9003, // DateTimeOriginal
            2,
            dt_bytes.len() as u32,
            &dt_offset,
        );
    }

    buf
}

fn append_value(buf: &mut Vec<u8>, bytes: &[u8]) -> [u8; 4] {
    if bytes.len() <= 4 {
        let mut inline = [0u8; 4];
        inline[..bytes.len()].copy_from_slice(bytes);
        inline
    } else {
        let offset = buf.len() as u32;
        buf.extend_from_slice(bytes);
        offset.to_le_bytes()
    }
}

fn write_entry(buf: &mut [u8], pos: usize, tag: u16, field_type: u16, count: u32, value: &[u8; 4]) {
    buf[pos..pos + 2].copy_from_slice(&tag.to_le_bytes());
    buf[pos + 2..pos + 4].copy_from_slice(&field_type.to_le_bytes());
    buf[pos + 4..pos + 8].copy_from_slice(&count.to_le_bytes());
    buf[pos + 8..pos + 12].copy_from_slice(value);
}
