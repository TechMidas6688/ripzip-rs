use std::io::{BufWriter, Write};
use std::path::Path;

use crate::error::{Result, RipzipError};
use crate::zip_format::central_dir::CentralDirEntry;
use crate::zip_format::eocd::Eocd;
use crate::zip_format::local_header::LocalFileHeader;
use crate::zip_format::zip64::{Zip64Eocd, Zip64EocdLocator};

use super::parallel::{CompressedData, CompressedEntry};

/// Tracks offset information for building the central directory.
struct EntryRecord {
    archive_name: String,
    compression_method: u16,
    crc32: u32,
    compressed_size: u64,
    uncompressed_size: u64,
    local_header_offset: u64,
    last_mod_time: u16,
    last_mod_date: u16,
    is_dir: bool,
}

/// Assemble pre-compressed entries into a valid ZIP file.
pub fn write_zip(
    entries: Vec<CompressedEntry>,
    output_path: &Path,
) -> Result<()> {
    let parent = output_path.parent().unwrap_or(Path::new("."));

    // Write to a temp file first, then rename for atomicity
    let temp_file = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| RipzipError::io_with_path(output_path, e))?;

    let mut writer = BufWriter::with_capacity(256 * 1024, &temp_file);
    let mut records = Vec::with_capacity(entries.len());
    let mut offset: u64 = 0;

    // Phase 1: Write local headers + data
    for entry in entries {
        let name_bytes = entry.archive_name.as_bytes();

        let header = LocalFileHeader::new(
            name_bytes,
            entry.compression_method,
            entry.crc32,
            entry.compressed_size,
            entry.uncompressed_size,
            entry.last_mod_time,
            entry.last_mod_date,
        );

        let local_offset = offset;
        header
            .write_to(&mut writer)
            .map_err(|e| RipzipError::io_with_path(output_path, e))?;
        offset += header.header_size();

        // Write compressed data
        match &entry.data {
            CompressedData::InMemory(data) => {
                writer
                    .write_all(data)
                    .map_err(|e| RipzipError::io_with_path(output_path, e))?;
                offset += data.len() as u64;
            }
            CompressedData::OnDisk(temp_path) => {
                let mut file = std::fs::File::open(&*temp_path)
                    .map_err(|e| RipzipError::io_with_path(&*temp_path, e))?;
                let copied = std::io::copy(&mut file, &mut writer)
                    .map_err(|e| RipzipError::io_with_path(&*temp_path, e))?;
                offset += copied;
                // temp_path drops here, auto-deleting the temp file
            }
            CompressedData::Empty => {}
        }

        records.push(EntryRecord {
            archive_name: entry.archive_name,
            compression_method: entry.compression_method,
            crc32: entry.crc32,
            compressed_size: entry.compressed_size,
            uncompressed_size: entry.uncompressed_size,
            local_header_offset: local_offset,
            last_mod_time: entry.last_mod_time,
            last_mod_date: entry.last_mod_date,
            is_dir: entry.is_dir,
        });
    }

    // Phase 2: Write central directory
    let central_dir_offset = offset;
    for record in &records {
        let name_bytes = record.archive_name.as_bytes();
        let cd_entry = CentralDirEntry::new(
            name_bytes,
            record.compression_method,
            record.crc32,
            record.compressed_size,
            record.uncompressed_size,
            record.local_header_offset,
            record.last_mod_time,
            record.last_mod_date,
            record.is_dir,
        );
        cd_entry
            .write_to(&mut writer)
            .map_err(|e| RipzipError::io_with_path(output_path, e))?;
        offset += cd_entry.entry_size();
    }

    let central_dir_size = offset - central_dir_offset;
    let num_entries = records.len() as u64;

    // Phase 3: Write ZIP64 EOCD + locator if needed
    let eocd = Eocd::new(num_entries, central_dir_size, central_dir_offset);

    if eocd.needs_zip64() {
        let zip64_eocd_offset = offset;
        let zip64_eocd = Zip64Eocd::new(num_entries, central_dir_size, central_dir_offset);
        zip64_eocd
            .write_to(&mut writer)
            .map_err(|e| RipzipError::io_with_path(output_path, e))?;
        offset += 56;

        let locator = Zip64EocdLocator::new(zip64_eocd_offset);
        locator
            .write_to(&mut writer)
            .map_err(|e| RipzipError::io_with_path(output_path, e))?;
        offset += 20;
        let _ = offset; // suppress unused warning
    }

    // Phase 4: Write EOCD
    eocd.write_to(&mut writer)
        .map_err(|e| RipzipError::io_with_path(output_path, e))?;

    // Flush and sync
    writer
        .flush()
        .map_err(|e| RipzipError::io_with_path(output_path, e))?;
    drop(writer);

    temp_file
        .as_file()
        .sync_all()
        .map_err(|e| RipzipError::io_with_path(output_path, e))?;

    // Atomic rename
    temp_file
        .persist(output_path)
        .map_err(|e| RipzipError::io_with_path(output_path, e.error))?;

    Ok(())
}
