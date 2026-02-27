pub mod parallel;
pub mod zip_reader;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rayon::prelude::*;

use crate::error::{Result, RipzipError};
use crate::fs_utils::{to_long_path, validate_extract_path};
use crate::progress::ProgressReporter;

use self::zip_reader::{parse_archive, parse_archive_from_reader, parse_local_header_data_offset, parse_local_header_data_offset_from_reader};

/// Threshold for mmap vs file-handle extraction.
pub(crate) const MMAP_THRESHOLD: u64 = 2 * 1024 * 1024 * 1024; // 2GB

/// Extract a ZIP archive to a directory.
///
/// Files are extracted in parallel using rayon. Each file is written
/// atomically (temp file + rename). CRC32 is validated for every entry.
pub fn extract_to_directory(
    archive_path: &Path,
    output_dir: &Path,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    if !archive_path.exists() {
        return Err(RipzipError::SourceNotFound(archive_path.to_path_buf()));
    }

    // Create output directory if it doesn't exist (with long path support)
    let output_dir_long = to_long_path(output_dir);
    std::fs::create_dir_all(&output_dir_long)
        .map_err(|e| RipzipError::io_with_path(output_dir, e))?;

    let file_size = std::fs::metadata(archive_path)
        .map_err(|e| RipzipError::io_with_path(archive_path, e))?
        .len();

    if file_size < MMAP_THRESHOLD {
        extract_mmap(archive_path, output_dir, progress)
    } else {
        extract_reader(archive_path, output_dir, progress)
    }
}

fn extract_mmap(
    archive_path: &Path,
    output_dir: &Path,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    let file = File::open(archive_path)
        .map_err(|e| RipzipError::io_with_path(archive_path, e))?;

    let mmap = unsafe {
        memmap2::Mmap::map(&file)
            .map_err(|e| RipzipError::io_with_path(archive_path, e))?
    };

    let archive = parse_archive(&mmap)?;

    // Validate all paths before extracting anything
    for entry in &archive.entries {
        validate_extract_path(&entry.file_name)?;
    }

    let total_files = archive.entries.iter().filter(|e| !e.is_dir).count() as u64;
    progress.start(total_files, archive.total_uncompressed_bytes);

    // Create directory entries first (sequential, ordered)
    let mut dirs: Vec<_> = archive.entries.iter().filter(|e| e.is_dir).collect();
    dirs.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    for entry in &dirs {
        let output_path = to_long_path(&output_dir.join(&entry.file_name));
        std::fs::create_dir_all(&output_path)
            .map_err(|e| RipzipError::io_with_path(&output_path, e))?;
    }

    // Extract file entries in parallel
    let files: Vec<_> = archive.entries.iter().filter(|e| !e.is_dir).collect();

    files.par_iter().try_for_each(|entry| {
        let data_offset = parse_local_header_data_offset(&mmap, entry.local_header_offset)?;
        parallel::extract_entry_mmap(entry, &mmap, data_offset, output_dir, progress)
    })?;

    progress.finish();
    Ok(())
}

fn extract_reader(
    archive_path: &Path,
    output_dir: &Path,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    let file = File::open(archive_path)
        .map_err(|e| RipzipError::io_with_path(archive_path, e))?;
    let mut reader = BufReader::new(file);

    let archive = parse_archive_from_reader(&mut reader)?;

    // Validate all paths
    for entry in &archive.entries {
        validate_extract_path(&entry.file_name)?;
    }

    let total_files = archive.entries.iter().filter(|e| !e.is_dir).count() as u64;
    progress.start(total_files, archive.total_uncompressed_bytes);

    // Create directory entries first
    let mut dirs: Vec<_> = archive.entries.iter().filter(|e| e.is_dir).collect();
    dirs.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    for entry in &dirs {
        let output_path = to_long_path(&output_dir.join(&entry.file_name));
        std::fs::create_dir_all(&output_path)
            .map_err(|e| RipzipError::io_with_path(&output_path, e))?;
    }

    // For large archives, each thread needs its own file handle
    let files: Vec<_> = archive.entries.iter().filter(|e| !e.is_dir).collect();

    files.par_iter().try_for_each(|entry| {
        let file = File::open(archive_path)
            .map_err(|e| RipzipError::io_with_path(archive_path, e))?;
        let mut reader = BufReader::new(file);

        let data_offset =
            parse_local_header_data_offset_from_reader(&mut reader, entry.local_header_offset)?;
        parallel::extract_entry_reader(entry, &mut reader, data_offset, output_dir, progress)
    })?;

    progress.finish();
    Ok(())
}
