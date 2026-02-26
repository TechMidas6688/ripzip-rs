use std::io::{Read, Write};
use std::path::Path;

use flate2::read::DeflateDecoder;

use crate::error::{Result, RipzipError};
use crate::fs_utils::to_long_path;
use crate::progress::ProgressReporter;
use crate::zip_format::crc::Crc32Hasher;
use crate::zip_format::{COMPRESSION_DEFLATED, COMPRESSION_STORED};

use super::zip_reader::ZipEntry;

const CHUNK_SIZE: usize = 256 * 1024;

/// Extract a single entry from mmap'd archive data.
pub fn extract_entry_mmap(
    entry: &ZipEntry,
    archive_data: &[u8],
    data_offset: u64,
    output_dir: &Path,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    let output_path = to_long_path(&output_dir.join(&entry.file_name));

    if entry.is_dir {
        std::fs::create_dir_all(&output_path)
            .map_err(|e| RipzipError::io_with_path(&output_path, e))?;
        return Ok(());
    }

    // Ensure parent directory exists
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| RipzipError::io_with_path(parent, e))?;
    }

    let start = data_offset as usize;
    let end = start + entry.compressed_size as usize;

    if end > archive_data.len() {
        return Err(RipzipError::InvalidArchive(format!(
            "entry data for '{}' extends beyond archive",
            entry.file_name
        )));
    }

    let compressed_data = &archive_data[start..end];

    match entry.compression_method {
        COMPRESSION_STORED => {
            extract_stored(compressed_data, &output_path, entry, progress)?;
        }
        COMPRESSION_DEFLATED => {
            extract_deflated(compressed_data, &output_path, entry, progress)?;
        }
        method => {
            return Err(RipzipError::UnsupportedCompression(method));
        }
    }

    Ok(())
}

/// Extract a single entry using a file reader (for large archives).
pub fn extract_entry_reader(
    entry: &ZipEntry,
    reader: &mut (impl Read + std::io::Seek),
    data_offset: u64,
    output_dir: &Path,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    let output_path = to_long_path(&output_dir.join(&entry.file_name));

    if entry.is_dir {
        std::fs::create_dir_all(&output_path)
            .map_err(|e| RipzipError::io_with_path(&output_path, e))?;
        return Ok(());
    }

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| RipzipError::io_with_path(parent, e))?;
    }

    // Read compressed data
    reader.seek(std::io::SeekFrom::Start(data_offset))?;
    let mut compressed_data = vec![0u8; entry.compressed_size as usize];
    reader.read_exact(&mut compressed_data)?;

    match entry.compression_method {
        COMPRESSION_STORED => {
            extract_stored(&compressed_data, &output_path, entry, progress)?;
        }
        COMPRESSION_DEFLATED => {
            extract_deflated(&compressed_data, &output_path, entry, progress)?;
        }
        method => {
            return Err(RipzipError::UnsupportedCompression(method));
        }
    }

    Ok(())
}

fn extract_stored(
    data: &[u8],
    output_path: &Path,
    entry: &ZipEntry,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    let crc = crate::zip_format::crc::crc32(data);

    if entry.uncompressed_size > 0 && crc != entry.crc32 {
        return Err(RipzipError::Crc32Mismatch {
            path: entry.file_name.clone(),
            expected: entry.crc32,
            actual: crc,
        });
    }

    // Atomic write via temp file
    let parent = output_path.parent().unwrap_or(Path::new("."));
    let temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| RipzipError::io_with_path(output_path, e))?;
    {
        let mut writer = std::io::BufWriter::new(&temp);
        writer
            .write_all(data)
            .map_err(|e| RipzipError::io_with_path(output_path, e))?;
        writer
            .flush()
            .map_err(|e| RipzipError::io_with_path(output_path, e))?;
    }
    temp.persist(output_path)
        .map_err(|e| RipzipError::io_with_path(output_path, e.error))?;

    progress.progress(entry.uncompressed_size);
    Ok(())
}

fn extract_deflated(
    compressed_data: &[u8],
    output_path: &Path,
    entry: &ZipEntry,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    let parent = output_path.parent().unwrap_or(Path::new("."));
    let temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| RipzipError::io_with_path(output_path, e))?;

    let mut crc_hasher = Crc32Hasher::new();
    let mut decoder = DeflateDecoder::new(compressed_data);
    let mut buf = vec![0u8; CHUNK_SIZE];

    {
        let mut writer = std::io::BufWriter::new(&temp);
        loop {
            let n = decoder
                .read(&mut buf)
                .map_err(|e| RipzipError::io_with_path(output_path, e))?;
            if n == 0 {
                break;
            }
            crc_hasher.update(&buf[..n]);
            writer
                .write_all(&buf[..n])
                .map_err(|e| RipzipError::io_with_path(output_path, e))?;
            progress.progress(n as u64);
        }
        writer
            .flush()
            .map_err(|e| RipzipError::io_with_path(output_path, e))?;
    }

    let actual_crc = crc_hasher.finalize();
    if entry.uncompressed_size > 0 && actual_crc != entry.crc32 {
        return Err(RipzipError::Crc32Mismatch {
            path: entry.file_name.clone(),
            expected: entry.crc32,
            actual: actual_crc,
        });
    }

    temp.persist(output_path)
        .map_err(|e| RipzipError::io_with_path(output_path, e.error))?;

    Ok(())
}
