use std::io::{Read, Write};
use std::path::PathBuf;

use flate2::Compression;
use flate2::write::DeflateEncoder;

use crate::error::{Result, RipzipError};
use crate::fs_utils::FileEntry;
use crate::progress::ProgressReporter;
use crate::zip_format::crc::Crc32Hasher;
use crate::zip_format::{COMPRESSION_DEFLATED, COMPRESSION_STORED};

/// Threshold for in-memory vs on-disk compression.
const LARGE_FILE_THRESHOLD: u64 = 64 * 1024 * 1024; // 64MB

/// Chunk size for streaming compression.
const CHUNK_SIZE: usize = 256 * 1024; // 256KB

/// A compressed entry ready for assembly into a ZIP file.
pub struct CompressedEntry {
    pub archive_name: String,
    pub compression_method: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub is_dir: bool,
    pub last_mod_time: u16,
    pub last_mod_date: u16,
    pub data: CompressedData,
}

pub enum CompressedData {
    /// Small file: compressed data held in memory.
    InMemory(Vec<u8>),
    /// Large file: compressed data stored in a temp file.
    OnDisk(PathBuf),
    /// Directory: no data.
    Empty,
}

/// Compress a single file entry.
pub fn compress_entry(
    entry: &FileEntry,
    compression_level: u32,
    progress: &dyn ProgressReporter,
) -> Result<CompressedEntry> {
    let (time, date) = crate::zip_format::datetime_to_msdos(entry.modified);

    if entry.is_dir {
        progress.progress(0);
        return Ok(CompressedEntry {
            archive_name: entry.archive_name.clone(),
            compression_method: COMPRESSION_STORED,
            crc32: 0,
            compressed_size: 0,
            uncompressed_size: 0,
            is_dir: true,
            last_mod_time: time,
            last_mod_date: date,
            data: CompressedData::Empty,
        });
    }

    if entry.size == 0 {
        progress.progress(0);
        return Ok(CompressedEntry {
            archive_name: entry.archive_name.clone(),
            compression_method: COMPRESSION_STORED,
            crc32: 0,
            compressed_size: 0,
            uncompressed_size: 0,
            is_dir: false,
            last_mod_time: time,
            last_mod_date: date,
            data: CompressedData::InMemory(Vec::new()),
        });
    }

    if entry.size < LARGE_FILE_THRESHOLD {
        compress_small_file(entry, compression_level, progress, time, date)
    } else {
        compress_large_file(entry, compression_level, progress, time, date)
    }
}

fn compress_small_file(
    entry: &FileEntry,
    compression_level: u32,
    progress: &dyn ProgressReporter,
    time: u16,
    date: u16,
) -> Result<CompressedEntry> {
    let data = std::fs::read(&entry.disk_path)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    let crc = crate::zip_format::crc::crc32(&data);
    let uncompressed_size = data.len() as u64;

    // Compress with DEFLATE
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(compression_level));
    encoder
        .write_all(&data)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
    let compressed = encoder
        .finish()
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    progress.progress(uncompressed_size);

    // If compression didn't help, store the data as-is
    if compressed.len() as u64 >= uncompressed_size {
        return Ok(CompressedEntry {
            archive_name: entry.archive_name.clone(),
            compression_method: COMPRESSION_STORED,
            crc32: crc,
            compressed_size: uncompressed_size,
            uncompressed_size,
            is_dir: false,
            last_mod_time: time,
            last_mod_date: date,
            data: CompressedData::InMemory(data),
        });
    }

    Ok(CompressedEntry {
        archive_name: entry.archive_name.clone(),
        compression_method: COMPRESSION_DEFLATED,
        crc32: crc,
        compressed_size: compressed.len() as u64,
        uncompressed_size,
        is_dir: false,
        last_mod_time: time,
        last_mod_date: date,
        data: CompressedData::InMemory(compressed),
    })
}

fn compress_large_file(
    entry: &FileEntry,
    compression_level: u32,
    progress: &dyn ProgressReporter,
    time: u16,
    date: u16,
) -> Result<CompressedEntry> {
    let mut file = std::fs::File::open(&entry.disk_path)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    let temp_file = tempfile::NamedTempFile::new()
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
    let temp_path = temp_file.path().to_path_buf();

    let mut crc_hasher = Crc32Hasher::new();
    let mut uncompressed_size: u64 = 0;

    {
        let mut encoder =
            DeflateEncoder::new(std::io::BufWriter::new(temp_file), Compression::new(compression_level));

        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
            if n == 0 {
                break;
            }
            crc_hasher.update(&buf[..n]);
            encoder
                .write_all(&buf[..n])
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
            uncompressed_size += n as u64;
            progress.progress(n as u64);
        }

        let temp_file = encoder
            .finish()
            .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
        temp_file
            .into_inner()
            .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e.into_error()))?;
    }

    let crc = crc_hasher.finalize();
    let compressed_size = std::fs::metadata(&temp_path)
        .map_err(|e| RipzipError::io_with_path(&temp_path, e))?
        .len();

    // If compression didn't help, fall back to stored
    // For large files, we'd need to re-read the original — for simplicity, we still
    // use the compressed version unless it's significantly larger
    if compressed_size >= uncompressed_size {
        // Re-read as stored — for truly large incompressible files
        std::fs::remove_file(&temp_path).ok();
        return compress_large_file_stored(entry, progress, time, date, crc, uncompressed_size);
    }

    Ok(CompressedEntry {
        archive_name: entry.archive_name.clone(),
        compression_method: COMPRESSION_DEFLATED,
        crc32: crc,
        compressed_size,
        uncompressed_size,
        is_dir: false,
        last_mod_time: time,
        last_mod_date: date,
        data: CompressedData::OnDisk(temp_path),
    })
}

fn compress_large_file_stored(
    entry: &FileEntry,
    _progress: &dyn ProgressReporter,
    time: u16,
    date: u16,
    crc: u32,
    uncompressed_size: u64,
) -> Result<CompressedEntry> {
    // For stored, we just reference the original file path
    // The ZIP writer will read directly from it
    // We use a copy to a temp file for atomicity
    let temp_file = tempfile::NamedTempFile::new()
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
    let temp_path = temp_file.path().to_path_buf();

    std::fs::copy(&entry.disk_path, &temp_path)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    Ok(CompressedEntry {
        archive_name: entry.archive_name.clone(),
        compression_method: COMPRESSION_STORED,
        crc32: crc,
        compressed_size: uncompressed_size,
        uncompressed_size,
        is_dir: false,
        last_mod_time: time,
        last_mod_date: date,
        data: CompressedData::OnDisk(temp_path),
    })
}
