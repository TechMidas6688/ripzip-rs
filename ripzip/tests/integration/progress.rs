use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, ProgressReporter};

struct MockReporter {
    started: Mutex<Option<(u64, u64)>>,
    bytes_reported: AtomicU64,
    finished: Mutex<bool>,
}

impl MockReporter {
    fn new() -> Self {
        Self {
            started: Mutex::new(None),
            bytes_reported: AtomicU64::new(0),
            finished: Mutex::new(false),
        }
    }

    fn total_bytes_reported(&self) -> u64 {
        self.bytes_reported.load(Ordering::Relaxed)
    }

    fn was_started(&self) -> bool {
        self.started.lock().unwrap().is_some()
    }

    fn was_finished(&self) -> bool {
        *self.finished.lock().unwrap()
    }

    fn start_info(&self) -> (u64, u64) {
        self.started.lock().unwrap().unwrap()
    }
}

impl ProgressReporter for MockReporter {
    fn start(&self, total_files: u64, total_bytes: u64) {
        *self.started.lock().unwrap() = Some((total_files, total_bytes));
    }

    fn progress(&self, bytes_delta: u64) {
        self.bytes_reported
            .fetch_add(bytes_delta, Ordering::Relaxed);
    }

    fn finish(&self) {
        *self.finished.lock().unwrap() = true;
    }
}

#[test]
fn test_compress_progress_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), "Hello").unwrap();
    fs::write(source.join("b.txt"), "World!").unwrap();

    let archive = tmp.path().join("test.zip");
    let reporter = MockReporter::new();
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &reporter,
    )
    .unwrap();

    assert!(reporter.was_started());
    assert!(reporter.was_finished());

    let (total_files, total_bytes) = reporter.start_info();
    assert_eq!(total_files, 2);
    assert_eq!(total_bytes, 11); // "Hello" + "World!"
}

#[test]
fn test_compress_progress_bytes_match_total() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let data = "x".repeat(5000);
    fs::write(source.join("file.txt"), &data).unwrap();

    let archive = tmp.path().join("test.zip");
    let reporter = MockReporter::new();
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &reporter,
    )
    .unwrap();

    let (_, total_bytes) = reporter.start_info();
    assert_eq!(total_bytes, 5000);
    assert_eq!(reporter.total_bytes_reported(), 5000);
}

#[test]
fn test_extract_progress_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("data.txt"), "Test data for extraction").unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &ripzip::NoProgress,
    )
    .unwrap();

    let extract_dir = tmp.path().join("extracted");
    let reporter = MockReporter::new();
    extract_to_directory(&archive, &extract_dir, &reporter).unwrap();

    assert!(reporter.was_started());
    assert!(reporter.was_finished());

    let (total_files, total_bytes) = reporter.start_info();
    assert_eq!(total_files, 1);
    assert_eq!(total_bytes, 24); // "Test data for extraction"
}

#[test]
fn test_extract_progress_bytes_match_total() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for i in 0..5 {
        fs::write(source.join(format!("f{i}.txt")), format!("Content {i}")).unwrap();
    }

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &ripzip::NoProgress,
    )
    .unwrap();

    let extract_dir = tmp.path().join("extracted");
    let reporter = MockReporter::new();
    extract_to_directory(&archive, &extract_dir, &reporter).unwrap();

    let (total_files, total_bytes) = reporter.start_info();
    assert_eq!(total_files, 5);
    assert_eq!(reporter.total_bytes_reported(), total_bytes);
}

#[test]
fn test_progress_empty_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let archive = tmp.path().join("test.zip");
    let reporter = MockReporter::new();
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &reporter,
    )
    .unwrap();

    assert!(reporter.was_started());
    assert!(reporter.was_finished());

    let (total_files, total_bytes) = reporter.start_info();
    assert_eq!(total_files, 0);
    assert_eq!(total_bytes, 0);
}
