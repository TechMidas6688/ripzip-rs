use byteorder::{LittleEndian, ReadBytesExt};
use std::io::{Cursor, Read, Seek, SeekFrom};

use crate::error::{Result, RipzipError};
use crate::zip_format::*;

/// A parsed ZIP entry from the central directory.
#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub file_name: String,
    pub compression_method: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub local_header_offset: u64,
    pub is_dir: bool,
    pub external_attributes: u32,
    pub version_made_by: u16,
}

/// Parsed archive metadata.
pub struct ArchiveInfo {
    pub entries: Vec<ZipEntry>,
    pub total_uncompressed_bytes: u64,
}

/// Parse a ZIP archive from a byte slice (mmap'd or fully read).
pub fn parse_archive(data: &[u8]) -> Result<ArchiveInfo> {
    if data.len() < 22 {
        return Err(RipzipError::InvalidArchive(
            "file too small to be a ZIP archive".to_string(),
        ));
    }

    // Find EOCD from end of file
    let eocd_offset = find_eocd(data)?;
    let mut cursor = Cursor::new(&data[eocd_offset..]);

    // Read EOCD
    let signature = cursor.read_u32::<LittleEndian>()?;
    if signature != EOCD_SIGNATURE {
        return Err(RipzipError::InvalidArchive(
            "EOCD signature mismatch".to_string(),
        ));
    }

    let _disk_number = cursor.read_u16::<LittleEndian>()?;
    let _disk_cd = cursor.read_u16::<LittleEndian>()?;
    let num_entries_disk = cursor.read_u16::<LittleEndian>()?;
    let num_entries_total = cursor.read_u16::<LittleEndian>()?;
    let cd_size_raw = cursor.read_u32::<LittleEndian>()?;
    let cd_offset_raw = cursor.read_u32::<LittleEndian>()?;
    let _comment_len = cursor.read_u16::<LittleEndian>()?;

    // Compute base offset for archives with prepended data (e.g.
    // self-extracting ZIPs).  In a standard archive the central directory
    // ends right where the EOCD begins, so eocd_offset == cd_offset +
    // cd_size.  Any excess is the prepend length.  For ZIP64 the raw
    // EOCD fields are sentinel values, so we skip the adjustment.
    let is_zip64 = num_entries_disk == 0xFFFF
        || num_entries_total == 0xFFFF
        || cd_size_raw == 0xFFFFFFFF
        || cd_offset_raw == 0xFFFFFFFF;

    let base_offset = if is_zip64 {
        0u64
    } else {
        eocd_offset as u64 - cd_size_raw as u64 - cd_offset_raw as u64
    };

    // Check for ZIP64 EOCD
    let (num_entries, cd_size, cd_offset) = if is_zip64 {
        parse_zip64_eocd(data, eocd_offset)?
    } else {
        (
            num_entries_total as u64,
            cd_size_raw as u64,
            cd_offset_raw as u64 + base_offset,
        )
    };

    // Parse central directory entries
    if cd_offset as usize + cd_size as usize > data.len() {
        return Err(RipzipError::InvalidArchive(
            "central directory extends beyond file".to_string(),
        ));
    }

    let mut entries = Vec::with_capacity(num_entries as usize);
    let mut pos = cd_offset as usize;
    let mut total_uncompressed = 0u64;

    for _ in 0..num_entries {
        let mut entry = parse_central_dir_entry(data, &mut pos)?;
        entry.local_header_offset += base_offset;
        total_uncompressed += entry.uncompressed_size;
        entries.push(entry);
    }

    Ok(ArchiveInfo {
        entries,
        total_uncompressed_bytes: total_uncompressed,
    })
}

/// Parse a ZIP archive from a seekable reader (for large archives).
pub fn parse_archive_from_reader<R: Read + Seek>(reader: &mut R) -> Result<ArchiveInfo> {
    let file_size = reader.seek(SeekFrom::End(0))?;

    if file_size < 22 {
        return Err(RipzipError::InvalidArchive(
            "file too small to be a ZIP archive".to_string(),
        ));
    }

    // Read last 65KB to find EOCD (max comment = 65535 + 22 byte EOCD)
    let search_start = file_size.saturating_sub(65557);
    let search_len = (file_size - search_start) as usize;
    reader.seek(SeekFrom::Start(search_start))?;

    let mut tail = vec![0u8; search_len];
    reader.read_exact(&mut tail)?;

    let eocd_rel = find_eocd(&tail)?;
    let eocd_abs = search_start + eocd_rel as u64;

    reader.seek(SeekFrom::Start(eocd_abs))?;

    let signature = reader.read_u32::<LittleEndian>()?;
    if signature != EOCD_SIGNATURE {
        return Err(RipzipError::InvalidArchive(
            "EOCD signature mismatch".to_string(),
        ));
    }

    let _disk_number = reader.read_u16::<LittleEndian>()?;
    let _disk_cd = reader.read_u16::<LittleEndian>()?;
    let num_entries_disk = reader.read_u16::<LittleEndian>()?;
    let num_entries_total = reader.read_u16::<LittleEndian>()?;
    let cd_size_raw = reader.read_u32::<LittleEndian>()?;
    let cd_offset_raw = reader.read_u32::<LittleEndian>()?;
    let _comment_len = reader.read_u16::<LittleEndian>()?;

    let is_zip64 = num_entries_disk == 0xFFFF
        || num_entries_total == 0xFFFF
        || cd_size_raw == 0xFFFFFFFF
        || cd_offset_raw == 0xFFFFFFFF;

    let base_offset = if is_zip64 {
        0u64
    } else {
        eocd_abs - cd_size_raw as u64 - cd_offset_raw as u64
    };

    let (num_entries, _cd_size, cd_offset) = if is_zip64 {
        parse_zip64_eocd(&tail, eocd_rel)?
    } else {
        (
            num_entries_total as u64,
            cd_size_raw as u64,
            cd_offset_raw as u64 + base_offset,
        )
    };

    // Read and parse central directory
    reader.seek(SeekFrom::Start(cd_offset))?;
    let mut cd_data = vec![0u8; (file_size - cd_offset) as usize]; // read from CD to end
    reader.read_exact(&mut cd_data)?;

    let mut entries = Vec::with_capacity(num_entries as usize);
    let mut pos = 0;
    let mut total_uncompressed = 0u64;

    for _ in 0..num_entries {
        let mut entry = parse_central_dir_entry(&cd_data, &mut pos)?;
        entry.local_header_offset += base_offset;
        total_uncompressed += entry.uncompressed_size;
        entries.push(entry);
    }

    Ok(ArchiveInfo {
        entries,
        total_uncompressed_bytes: total_uncompressed,
    })
}

fn find_eocd(data: &[u8]) -> Result<usize> {
    let sig = EOCD_SIGNATURE.to_le_bytes();

    // Search backwards from end
    for i in (0..data.len().saturating_sub(3)).rev() {
        if data[i..i + 4] == sig {
            return Ok(i);
        }
    }

    Err(RipzipError::InvalidArchive(
        "could not find End of Central Directory record".to_string(),
    ))
}

fn parse_zip64_eocd(data: &[u8], eocd_offset: usize) -> Result<(u64, u64, u64)> {
    // ZIP64 EOCD locator is 20 bytes before the EOCD
    if eocd_offset < 20 {
        return Err(RipzipError::InvalidArchive(
            "no room for ZIP64 EOCD locator".to_string(),
        ));
    }

    let locator_offset = eocd_offset - 20;
    let mut cursor = Cursor::new(&data[locator_offset..]);

    let sig = cursor.read_u32::<LittleEndian>()?;
    if sig != ZIP64_EOCD_LOCATOR_SIGNATURE {
        return Err(RipzipError::InvalidArchive(
            "ZIP64 EOCD locator signature mismatch".to_string(),
        ));
    }

    let _disk = cursor.read_u32::<LittleEndian>()?;
    let zip64_eocd_offset = cursor.read_u64::<LittleEndian>()?;
    let _total_disks = cursor.read_u32::<LittleEndian>()?;

    // Parse ZIP64 EOCD
    if zip64_eocd_offset as usize >= data.len() {
        // ZIP64 EOCD might be at an absolute offset outside our buffer
        // For the mmap path, data is the entire file, so this shouldn't happen
        // For the reader path, we may need to use absolute offsets
        return Err(RipzipError::InvalidArchive(
            "ZIP64 EOCD offset beyond data".to_string(),
        ));
    }

    let mut cursor = Cursor::new(&data[zip64_eocd_offset as usize..]);

    let sig = cursor.read_u32::<LittleEndian>()?;
    if sig != ZIP64_EOCD_SIGNATURE {
        return Err(RipzipError::InvalidArchive(
            "ZIP64 EOCD signature mismatch".to_string(),
        ));
    }

    let _size = cursor.read_u64::<LittleEndian>()?;
    let _version_made = cursor.read_u16::<LittleEndian>()?;
    let _version_needed = cursor.read_u16::<LittleEndian>()?;
    let _disk_number = cursor.read_u32::<LittleEndian>()?;
    let _disk_cd = cursor.read_u32::<LittleEndian>()?;
    let _entries_disk = cursor.read_u64::<LittleEndian>()?;
    let entries_total = cursor.read_u64::<LittleEndian>()?;
    let cd_size = cursor.read_u64::<LittleEndian>()?;
    let cd_offset = cursor.read_u64::<LittleEndian>()?;

    Ok((entries_total, cd_size, cd_offset))
}

fn parse_central_dir_entry(data: &[u8], pos: &mut usize) -> Result<ZipEntry> {
    if *pos + 46 > data.len() {
        return Err(RipzipError::InvalidArchive(
            "central directory entry truncated".to_string(),
        ));
    }

    let mut cursor = Cursor::new(&data[*pos..]);

    let sig = cursor.read_u32::<LittleEndian>()?;
    if sig != CENTRAL_DIR_HEADER_SIGNATURE {
        return Err(RipzipError::InvalidArchive(format!(
            "expected central directory signature at offset {}, got {sig:#010x}",
            *pos
        )));
    }

    let version_made_by = cursor.read_u16::<LittleEndian>()?;
    let _version_needed = cursor.read_u16::<LittleEndian>()?;
    let _flags = cursor.read_u16::<LittleEndian>()?;
    let compression_method = cursor.read_u16::<LittleEndian>()?;
    let _time = cursor.read_u16::<LittleEndian>()?;
    let _date = cursor.read_u16::<LittleEndian>()?;
    let crc32 = cursor.read_u32::<LittleEndian>()?;
    let compressed_size_32 = cursor.read_u32::<LittleEndian>()?;
    let uncompressed_size_32 = cursor.read_u32::<LittleEndian>()?;
    let name_len = cursor.read_u16::<LittleEndian>()? as usize;
    let extra_len = cursor.read_u16::<LittleEndian>()? as usize;
    let comment_len = cursor.read_u16::<LittleEndian>()? as usize;
    let _disk_start = cursor.read_u16::<LittleEndian>()?;
    let _internal_attr = cursor.read_u16::<LittleEndian>()?;
    let external_attributes = cursor.read_u32::<LittleEndian>()?;
    let local_header_offset_32 = cursor.read_u32::<LittleEndian>()?;

    let header_end = *pos + 46;
    if header_end + name_len + extra_len + comment_len > data.len() {
        return Err(RipzipError::InvalidArchive(
            "central directory entry extends beyond data".to_string(),
        ));
    }

    let name_bytes = &data[header_end..header_end + name_len];
    let file_name = String::from_utf8_lossy(name_bytes).into_owned();

    let extra_data = &data[header_end + name_len..header_end + name_len + extra_len];

    // Parse ZIP64 extra field if sizes are 0xFFFFFFFF
    let mut compressed_size = compressed_size_32 as u64;
    let mut uncompressed_size = uncompressed_size_32 as u64;
    let mut local_header_offset = local_header_offset_32 as u64;

    if compressed_size == 0xFFFFFFFF
        || uncompressed_size == 0xFFFFFFFF
        || local_header_offset == 0xFFFFFFFF
    {
        parse_zip64_extra(
            extra_data,
            &mut uncompressed_size,
            &mut compressed_size,
            &mut local_header_offset,
            uncompressed_size_32,
            compressed_size_32,
            local_header_offset_32,
        )?;
    }

    let is_dir = file_name.ends_with('/') || (external_attributes & 0x10) != 0;

    *pos = header_end + name_len + extra_len + comment_len;

    Ok(ZipEntry {
        file_name,
        compression_method,
        crc32,
        compressed_size,
        uncompressed_size,
        local_header_offset,
        is_dir,
        external_attributes,
        version_made_by,
    })
}

fn parse_zip64_extra(
    extra_data: &[u8],
    uncompressed_size: &mut u64,
    compressed_size: &mut u64,
    local_header_offset: &mut u64,
    uncompressed_32: u32,
    compressed_32: u32,
    offset_32: u32,
) -> Result<()> {
    let mut pos = 0;
    while pos + 4 <= extra_data.len() {
        let mut cursor = Cursor::new(&extra_data[pos..]);
        let tag = cursor.read_u16::<LittleEndian>()?;
        let size = cursor.read_u16::<LittleEndian>()? as usize;

        if tag == ZIP64_EXTRA_FIELD_TAG {
            let field_data = &extra_data[pos + 4..pos + 4 + size];
            let mut cursor = Cursor::new(field_data);
            let mut field_pos = 0;

            // Fields are present in order only if the corresponding
            // 32-bit field is 0xFFFFFFFF
            if uncompressed_32 == 0xFFFFFFFF && field_pos + 8 <= size {
                *uncompressed_size = cursor.read_u64::<LittleEndian>()?;
                field_pos += 8;
            }
            if compressed_32 == 0xFFFFFFFF && field_pos + 8 <= size {
                *compressed_size = cursor.read_u64::<LittleEndian>()?;
                field_pos += 8;
            }
            if offset_32 == 0xFFFFFFFF && field_pos + 8 <= size {
                *local_header_offset = cursor.read_u64::<LittleEndian>()?;
            }

            return Ok(());
        }

        pos += 4 + size;
    }

    Err(RipzipError::InvalidArchive(
        "ZIP64 extra field not found but sizes indicate ZIP64".to_string(),
    ))
}

/// Parse local file header to find the actual data offset.
/// Returns the offset where file data begins.
pub fn parse_local_header_data_offset(data: &[u8], local_header_offset: u64) -> Result<u64> {
    let offset = local_header_offset as usize;
    if offset + 30 > data.len() {
        return Err(RipzipError::InvalidArchive(
            "local header truncated".to_string(),
        ));
    }

    let mut cursor = Cursor::new(&data[offset..]);

    let sig = cursor.read_u32::<LittleEndian>()?;
    if sig != LOCAL_FILE_HEADER_SIGNATURE {
        return Err(RipzipError::InvalidArchive(format!(
            "expected local file header at offset {offset}, got {sig:#010x}"
        )));
    }

    // Skip to filename/extra lengths at offset 26/28
    cursor.seek(SeekFrom::Current(22))?; // skip 22 bytes after signature
    let name_len = cursor.read_u16::<LittleEndian>()? as u64;
    let extra_len = cursor.read_u16::<LittleEndian>()? as u64;

    Ok(local_header_offset + 30 + name_len + extra_len)
}

/// Parse local file header from a reader at a given offset.
pub fn parse_local_header_data_offset_from_reader<R: Read + Seek>(
    reader: &mut R,
    local_header_offset: u64,
) -> Result<u64> {
    reader.seek(SeekFrom::Start(local_header_offset))?;

    let sig = reader.read_u32::<LittleEndian>()?;
    if sig != LOCAL_FILE_HEADER_SIGNATURE {
        return Err(RipzipError::InvalidArchive(format!(
            "expected local file header at offset {local_header_offset}, got {sig:#010x}"
        )));
    }

    reader.seek(SeekFrom::Current(22))?;
    let name_len = reader.read_u16::<LittleEndian>()? as u64;
    let extra_len = reader.read_u16::<LittleEndian>()? as u64;

    Ok(local_header_offset + 30 + name_len + extra_len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_eocd_minimal() {
        // Construct a minimal valid EOCD
        let mut data = vec![0u8; 22];
        data[0..4].copy_from_slice(&EOCD_SIGNATURE.to_le_bytes());
        assert_eq!(find_eocd(&data).unwrap(), 0);
    }

    #[test]
    fn test_find_eocd_with_prefix() {
        let mut data = vec![0u8; 100];
        data[78..82].copy_from_slice(&EOCD_SIGNATURE.to_le_bytes());
        assert_eq!(find_eocd(&data).unwrap(), 78);
    }

    #[test]
    fn test_find_eocd_not_found() {
        let data = vec![0u8; 100];
        assert!(find_eocd(&data).is_err());
    }
}
