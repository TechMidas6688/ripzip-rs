pub mod parallel;
pub mod zip_writer;

use std::path::Path;

use rayon::prelude::*;

use crate::error::{Result, RipzipError};
use crate::fs_utils::{self, FileEntry};
use crate::progress::ProgressReporter;
use crate::CompressionMethod;

use self::parallel::compress_entry;
use self::zip_writer::write_zip;

/// Default threshold when available memory cannot be determined.
const DEFAULT_IN_MEMORY_THRESHOLD: u64 = 64 * 1024 * 1024; // 64MB

/// Never load a single file larger than this into memory, regardless of budget.
const MAX_IN_MEMORY_THRESHOLD: u64 = 256 * 1024 * 1024; // 256MB

/// Hard cap on memory budget regardless of available RAM.
const MEMORY_BUDGET_CAP: u64 = 400 * 1024 * 1024; // 400MB

/// Never use a threshold below this, even under extreme thread counts.
const MIN_IN_MEMORY_THRESHOLD: u64 = 1024 * 1024; // 1MB

/// After `.collect()`, all in-memory results coexist. Cap their total at budget × this multiplier.
const ACCUMULATED_BUDGET_MULTIPLIER: u64 = 3;

/// Compress a directory into a ZIP archive.
///
/// Files are compressed in parallel using rayon. The resulting archive
/// is written atomically (temp file + rename).
pub fn compress_directory(
    source_dir: &Path,
    output_path: &Path,
    compression_level: u32,
    method: CompressionMethod,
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

    let in_memory_threshold = compute_in_memory_threshold(&entries);
    let temp_dir = output_path.parent().unwrap_or(Path::new("."));

    progress.start(total_files, total_bytes);

    // Parallel compression
    let compressed: Result<Vec<_>> = entries
        .par_iter()
        .map(|entry| {
            compress_entry(
                entry,
                compression_level,
                method,
                progress,
                in_memory_threshold,
                temp_dir,
            )
        })
        .collect();

    let mut compressed = compressed?;

    // Sort by archive name for deterministic output
    compressed.sort_by(|a, b| a.archive_name.cmp(&b.archive_name));

    // Assemble ZIP
    write_zip(compressed, output_path)?;

    progress.finish();
    Ok(())
}

/// Compute the file-size threshold for in-memory vs on-disk compression.
///
/// Files smaller than the returned threshold are compressed in memory;
/// larger files stream through temporary files on disk.
///
/// Queries system state (available RAM, rayon thread count) and delegates
/// to the pure [`compute_threshold_inner`] function.
fn compute_in_memory_threshold(entries: &[FileEntry]) -> u64 {
    let budget = match available_memory_bytes() {
        Some(avail) => (avail / 4).min(MEMORY_BUDGET_CAP),
        None => return DEFAULT_IN_MEMORY_THRESHOLD,
    };

    let file_sizes: Vec<u64> = entries
        .iter()
        .filter(|e| !e.is_dir && e.size > 0)
        .map(|e| e.size)
        .collect();

    let num_threads = rayon::current_num_threads() as u64;

    compute_threshold_inner(&file_sizes, budget, num_threads)
}

/// Pure, testable threshold computation.
///
/// Uses two constraints to balance speed (in-memory) and safety (no OOM):
///
/// 1. **Concurrent compression budget** — each rayon worker holds up to
///    `file_size × 2` bytes peak (original + compressed buffer), so the
///    per-file threshold is `budget / (num_threads × 2)`.
///
/// 2. **Accumulated results safety cap** — after `.collect()`, all
///    `InMemory` entries coexist. In the worst case (incompressible data)
///    that's the sum of uncompressed sizes. Cap at `budget × 3`.
fn compute_threshold_inner(file_sizes: &[u64], budget: u64, num_threads: u64) -> u64 {
    if file_sizes.is_empty() {
        return DEFAULT_IN_MEMORY_THRESHOLD;
    }

    // Primary: per-file threshold from concurrent cost
    let mut threshold =
        (budget / (num_threads.max(1) * 2)).clamp(MIN_IN_MEMORY_THRESHOLD, MAX_IN_MEMORY_THRESHOLD);

    // Secondary: accumulated safety cap
    let accumulated_cap = budget.saturating_mul(ACCUMULATED_BUDGET_MULTIPLIER);
    let mut sizes = file_sizes.to_vec();
    sizes.sort_unstable();

    let total_below: u64 = sizes.iter().take_while(|&&s| s < threshold).sum();

    if total_below > accumulated_cap {
        let mut running: u64 = 0;
        let mut tightened = MIN_IN_MEMORY_THRESHOLD;
        for &size in &sizes {
            if size >= threshold {
                break;
            }
            if running.saturating_add(size) > accumulated_cap {
                tightened = size;
                break;
            }
            running += size;
        }
        threshold = tightened.clamp(MIN_IN_MEMORY_THRESHOLD, threshold);
    }

    threshold.clamp(MIN_IN_MEMORY_THRESHOLD, MAX_IN_MEMORY_THRESHOLD)
}

fn available_memory_bytes() -> Option<u64> {
    use sysinfo::{MemoryRefreshKind, System};

    let mut sys = System::new();
    sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
    let avail = sys.available_memory();
    if avail > 0 {
        Some(avail)
    } else {
        None
    }
}

#[cfg(test)]
mod threshold_tests {
    use super::*;

    const MB: u64 = 1024 * 1024;
    const BUDGET_400MB: u64 = 400 * MB;

    /// 200 × 5MB log files, 28 threads, 400MB budget.
    /// threshold = 400MB / (28 × 2) ≈ 7.1MB → all 5MB files stay in-memory.
    #[test]
    fn scenario_200x5mb_logs() {
        let sizes = vec![5 * MB; 200];
        let threshold = compute_threshold_inner(&sizes, BUDGET_400MB, 28);
        assert!(
            threshold > 5 * MB,
            "5MB files should be in-memory, threshold={threshold}"
        );
    }

    /// 50 × 20MB blobs, 28 threads, 400MB budget.
    /// threshold ≈ 7.1MB → 20MB files go to disk.
    #[test]
    fn scenario_50x20mb_blobs() {
        let sizes = vec![20 * MB; 50];
        let threshold = compute_threshold_inner(&sizes, BUDGET_400MB, 28);
        assert!(
            threshold <= 20 * MB,
            "20MB files should go to disk, threshold={threshold}"
        );
    }

    /// 10,000 × 300B source files → all in-memory, threshold unaffected.
    #[test]
    fn scenario_10k_small_source() {
        let sizes = vec![300u64; 10_000];
        let threshold = compute_threshold_inner(&sizes, BUDGET_400MB, 28);
        assert!(
            threshold > 300,
            "tiny files should always be in-memory, threshold={threshold}"
        );
    }

    /// Mixed: 5000 × 500B source + 20 × 10MB assets.
    /// Small files in-memory, 10MB assets to disk (threshold ≈ 7.1MB).
    #[test]
    fn scenario_mixed_workload() {
        let mut sizes: Vec<u64> = vec![500; 5_000];
        sizes.extend(vec![10 * MB; 20]);
        let threshold = compute_threshold_inner(&sizes, BUDGET_400MB, 28);
        assert!(
            threshold > 500,
            "500B files should be in-memory, threshold={threshold}"
        );
        assert!(
            threshold <= 10 * MB,
            "10MB assets should go to disk, threshold={threshold}"
        );
    }

    /// 1000 × 6MB incompressible files — accumulated cap triggers.
    /// total_below = 6000MB >> accumulated_cap = 1200MB → threshold tightens.
    #[test]
    fn scenario_1000x6mb_incompressible() {
        let sizes = vec![6 * MB; 1_000];
        let threshold = compute_threshold_inner(&sizes, BUDGET_400MB, 28);
        // Primary threshold ≈ 7.1MB, so all 6MB files are below it.
        // total_below = 6000MB > accumulated_cap(1200MB) → must tighten.
        // After tightening, threshold should be <= 6MB so files go to disk.
        assert!(
            threshold <= 6 * MB,
            "accumulated cap should push 6MB files to disk, threshold={threshold}"
        );
    }

    /// Single thread: threshold = budget / 2 = 200MB (clamped to MAX 256MB).
    #[test]
    fn single_thread() {
        let sizes = vec![100 * MB; 2];
        let threshold = compute_threshold_inner(&sizes, BUDGET_400MB, 1);
        assert_eq!(threshold, 200 * MB);
    }

    /// Zero threads treated as 1 (no division by zero).
    #[test]
    fn zero_threads_no_panic() {
        let sizes = vec![10 * MB; 5];
        let threshold = compute_threshold_inner(&sizes, BUDGET_400MB, 0);
        assert!(threshold >= MIN_IN_MEMORY_THRESHOLD);
    }

    /// Empty file list → default threshold.
    #[test]
    fn empty_files() {
        let threshold = compute_threshold_inner(&[], BUDGET_400MB, 28);
        assert_eq!(threshold, DEFAULT_IN_MEMORY_THRESHOLD);
    }

    /// Threshold never drops below MIN_IN_MEMORY_THRESHOLD even with
    /// a very small budget and many threads.
    #[test]
    fn min_threshold_floor() {
        let sizes = vec![512; 100]; // 512 bytes each
        let threshold = compute_threshold_inner(&sizes, MB, 256);
        assert!(
            threshold >= MIN_IN_MEMORY_THRESHOLD,
            "threshold should not drop below MIN, threshold={threshold}"
        );
    }

    /// Threshold never exceeds MAX_IN_MEMORY_THRESHOLD even with
    /// a huge budget and single thread.
    #[test]
    fn max_threshold_ceiling() {
        let sizes = vec![MB; 2];
        let huge_budget = 10 * 1024 * MB; // 10GB
        let threshold = compute_threshold_inner(&sizes, huge_budget, 1);
        assert_eq!(threshold, MAX_IN_MEMORY_THRESHOLD);
    }
}
