use std::sync::atomic::{AtomicU64, Ordering};

use indicatif::{ProgressBar, ProgressStyle};
use ripzip::ProgressReporter;

pub struct IndicatifReporter {
    bar: ProgressBar,
    total_files: AtomicU64,
}

impl IndicatifReporter {
    pub fn new() -> Self {
        Self {
            bar: ProgressBar::hidden(),
            total_files: AtomicU64::new(0),
        }
    }
}

impl ProgressReporter for IndicatifReporter {
    fn start(&self, total_files: u64, total_bytes: u64) {
        self.total_files.store(total_files, Ordering::Relaxed);
        self.bar.set_length(total_bytes);
        self.bar.set_style(
            ProgressStyle::default_bar()
                .template("{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {bytes}/{total_bytes} ({binary_bytes_per_sec})")
                .unwrap()
                .progress_chars("#>-"),
        );
        self.bar.reset();
    }

    fn progress(&self, bytes_delta: u64) {
        self.bar.inc(bytes_delta);
    }

    fn finish(&self) {
        let files = self.total_files.load(Ordering::Relaxed);
        self.bar
            .finish_with_message(format!("{files} files processed"));
    }
}
