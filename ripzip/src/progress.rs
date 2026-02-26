/// Trait for receiving progress updates during compression/extraction.
///
/// All methods may be called from worker threads, so implementations
/// must be `Send + Sync`.
pub trait ProgressReporter: Send + Sync {
    /// Called once before processing begins.
    ///
    /// `total_bytes` is the total *uncompressed* bytes — known upfront from
    /// directory walking (compress) or central directory parsing (extract).
    fn start(&self, total_files: u64, total_bytes: u64);

    /// Called frequently as bytes are processed.
    ///
    /// `bytes_delta` is the number of new uncompressed bytes just processed.
    /// Called from worker threads during compression/decompression of each
    /// chunk, so progress is smooth even for multi-GB files.
    fn progress(&self, bytes_delta: u64);

    /// Called once after all processing is complete.
    fn finish(&self);
}

/// A no-op reporter for when progress isn't needed.
pub struct NoProgress;

impl ProgressReporter for NoProgress {
    fn start(&self, _total_files: u64, _total_bytes: u64) {}
    fn progress(&self, _bytes_delta: u64) {}
    fn finish(&self) {}
}
