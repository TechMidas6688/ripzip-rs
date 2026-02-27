use std::io::{Read, Write};
use std::path::Path;

use flate2::write::DeflateEncoder;
use flate2::Compression;
use tempfile::TempPath;

use crate::error::{Result, RipzipError};
use crate::fs_utils::FileEntry;
use crate::progress::ProgressReporter;
use crate::zip_format::crc::Crc32Hasher;
use crate::zip_format::{COMPRESSION_DEFLATED, COMPRESSION_STORED, COMPRESSION_ZSTD};
use crate::CompressionMethod;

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
    /// The TempPath keeps the file alive until this entry is consumed.
    OnDisk(TempPath),
    /// Directory: no data.
    Empty,
}

/// Compress a single file entry.
///
/// Files smaller than `in_memory_threshold` are compressed entirely in memory;
/// larger files stream through temporary files on disk.
pub fn compress_entry(
    entry: &FileEntry,
    compression_level: u32,
    method: CompressionMethod,
    progress: &dyn ProgressReporter,
    in_memory_threshold: u64,
    temp_dir: &Path,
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

    if entry.size < in_memory_threshold {
        compress_small_file(entry, compression_level, method, progress, time, date)
    } else {
        compress_large_file(
            entry,
            compression_level,
            method,
            progress,
            time,
            date,
            temp_dir,
        )
    }
}

fn compress_small_file(
    entry: &FileEntry,
    compression_level: u32,
    method: CompressionMethod,
    progress: &dyn ProgressReporter,
    time: u16,
    date: u16,
) -> Result<CompressedEntry> {
    let data = std::fs::read(&entry.disk_path)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    let crc = crate::zip_format::crc::crc32(&data);
    let uncompressed_size = data.len() as u64;

    // Compress with the selected method
    let (compressed, zip_method) = match method {
        CompressionMethod::Deflate => {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(compression_level));
            encoder
                .write_all(&data)
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
            let compressed = encoder
                .finish()
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
            (compressed, COMPRESSION_DEFLATED)
        }
        CompressionMethod::Zstd => {
            let level = compression_level.min(22) as i32;
            let compressed = zstd::encode_all(&data[..], level)
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
            (compressed, COMPRESSION_ZSTD)
        }
    };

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
        compression_method: zip_method,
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
    method: CompressionMethod,
    progress: &dyn ProgressReporter,
    time: u16,
    date: u16,
    temp_dir: &Path,
) -> Result<CompressedEntry> {
    let mut file = std::fs::File::open(&entry.disk_path)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    let temp_file = tempfile::NamedTempFile::new_in(temp_dir)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    let mut crc_hasher = Crc32Hasher::new();
    let mut uncompressed_size: u64 = 0;

    let zip_method: u16;
    let temp_path: TempPath;

    match method {
        CompressionMethod::Deflate => {
            zip_method = COMPRESSION_DEFLATED;
            let mut encoder = DeflateEncoder::new(
                std::io::BufWriter::new(temp_file),
                Compression::new(compression_level),
            );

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

            let buf_writer = encoder
                .finish()
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
            let tf = buf_writer
                .into_inner()
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e.into_error()))?;
            temp_path = tf.into_temp_path();
        }
        CompressionMethod::Zstd => {
            zip_method = COMPRESSION_ZSTD;
            let level = compression_level.min(22) as i32;
            let mut encoder = zstd::Encoder::new(std::io::BufWriter::new(temp_file), level)
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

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

            let buf_writer = encoder
                .finish()
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;
            let tf = buf_writer
                .into_inner()
                .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e.into_error()))?;
            temp_path = tf.into_temp_path();
        }
    }

    let crc = crc_hasher.finalize();
    let compressed_size = std::fs::metadata(&temp_path)
        .map_err(|e| RipzipError::io_with_path(&*temp_path, e))?
        .len();

    // If compression didn't help, fall back to stored
    if compressed_size >= uncompressed_size {
        drop(temp_path);
        return compress_large_file_stored(
            entry,
            progress,
            time,
            date,
            crc,
            uncompressed_size,
            temp_dir,
        );
    }

    Ok(CompressedEntry {
        archive_name: entry.archive_name.clone(),
        compression_method: zip_method,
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
    temp_dir: &Path,
) -> Result<CompressedEntry> {
    // Copy to a temp file so the ZIP writer can read from it
    let temp_file = tempfile::NamedTempFile::new_in(temp_dir)
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    std::fs::copy(&entry.disk_path, temp_file.path())
        .map_err(|e| RipzipError::io_with_path(&entry.disk_path, e))?;

    let temp_path = temp_file.into_temp_path();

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
