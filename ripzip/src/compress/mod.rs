pub mod parallel;
pub mod zip_writer;

use std::path::Path;

use rayon::prelude::*;

use crate::error::{Result, RipzipError};
use crate::fs_utils;
use crate::progress::ProgressReporter;

use self::parallel::compress_entry;
use self::zip_writer::write_zip;

/// Compress a directory into a ZIP archive.
///
/// Files are compressed in parallel using rayon. The resulting archive
/// is written atomically (temp file + rename).
pub fn compress_directory(
    source_dir: &Path,
    output_path: &Path,
    compression_level: u32,
    progress: &dyn ProgressReporter,
) -> Result<()> {
    // Validate source
    if !source_dir.exists() {
        return Err(RipzipError::SourceNotFound(source_dir.to_path_buf()));
    }
    if !source_dir.is_dir() {
        return Err(RipzipError::SourceNotFound(source_dir.to_path_buf()));
    }

    // Validate output parent exists
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            return Err(RipzipError::TargetDirNotFound(parent.to_path_buf()));
        }
    }

    // Walk directory
    let entries = fs_utils::walk_directory(source_dir)?;
    let total_files = entries.iter().filter(|e| !e.is_dir).count() as u64;
    let total_bytes: u64 = entries.iter().map(|e| e.size).sum();

    progress.start(total_files, total_bytes);

    // Parallel compression
    let compressed: Result<Vec<_>> = entries
        .par_iter()
        .map(|entry| compress_entry(entry, compression_level, progress))
        .collect();

    let mut compressed = compressed?;

    // Sort by archive name for deterministic output
    compressed.sort_by(|a, b| a.archive_name.cmp(&b.archive_name));

    // Assemble ZIP
    write_zip(compressed, output_path)?;

    progress.finish();
    Ok(())
}
