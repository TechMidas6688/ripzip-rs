pub mod compress;
pub mod error;
pub mod extract;
pub mod fs_utils;
pub mod progress;
pub mod zip_format;

use std::path::Path;

pub use error::{Result, RipzipError};
pub use progress::{NoProgress, ProgressReporter};

/// Compression method to use when creating a ZIP archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionMethod {
    /// DEFLATE (method 8) — widely compatible, good compression.
    Deflate,
    /// Zstandard (method 93) — faster compression and decompression at similar ratios.
    Zstd,
}

impl Default for CompressionMethod {
    fn default() -> Self {
        Self::Deflate
    }
}

/// Compress a directory into a ZIP archive.
///
/// All files under `source_dir` are compressed in parallel.
/// The output archive is written atomically — if the process crashes mid-write,
/// no partial file is left behind.
///
/// # Arguments
/// * `source_dir` — Directory to compress (must exist)
/// * `output_path` — Path for the output .zip file
/// * `compression_level` — Compression level (1 = fastest, 9 = best compression)
/// * `method` — Compression algorithm to use (Deflate or Zstd)
/// * `progress` — Progress reporter for tracking progress
///
/// # Errors
/// Returns `RipzipError` if the source doesn't exist, I/O fails, etc.
pub fn compress_directory(
    source_dir: &Path,
    output_path: &Path,
    compression_level: u32,
    method: CompressionMethod,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    compress::compress_directory(source_dir, output_path, compression_level, method, progress)
}

/// Extract a ZIP archive to a directory.
///
/// All entries are extracted in parallel. Each file is CRC32-validated
/// and written atomically. Path traversal attacks are rejected before
/// any extraction begins.
///
/// # Arguments
/// * `archive_path` — Path to the .zip file
/// * `output_dir` — Directory to extract into (created if needed)
/// * `progress` — Progress reporter for tracking progress
///
/// # Errors
/// Returns `RipzipError` on corrupt archives, CRC mismatches, path traversal, etc.
pub fn extract_to_directory(
    archive_path: &Path,
    output_dir: &Path,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    extract::extract_to_directory(archive_path, output_dir, progress)
}

/// List entries in a ZIP archive without extracting.
pub fn list_archive(archive_path: &Path) -> Result<Vec<extract::zip_reader::ZipEntry>> {
    let file = std::fs::File::open(archive_path)
        .map_err(|e| RipzipError::io_with_path(archive_path, e))?;

    let file_size = file.metadata()
        .map_err(|e| RipzipError::io_with_path(archive_path, e))?
        .len();

    if file_size < extract::MMAP_THRESHOLD {
        let mmap = unsafe {
            memmap2::Mmap::map(&file)
                .map_err(|e| RipzipError::io_with_path(archive_path, e))?
        };
        let archive = extract::zip_reader::parse_archive(&mmap)?;
        Ok(archive.entries)
    } else {
        let mut reader = std::io::BufReader::new(file);
        let archive = extract::zip_reader::parse_archive_from_reader(&mut reader)?;
        Ok(archive.entries)
    }
}
