use std::fs;
use std::path::Path;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

fn assert_dirs_equal(a: &Path, b: &Path) {
    let mut a_files: Vec<_> = walkdir::WalkDir::new(a)
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = e.path().strip_prefix(a).unwrap().to_path_buf();
            let contents = fs::read(e.path()).unwrap();
            (rel, contents)
        })
        .collect();

    let mut b_files: Vec<_> = walkdir::WalkDir::new(b)
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = e.path().strip_prefix(b).unwrap().to_path_buf();
            let contents = fs::read(e.path()).unwrap();
            (rel, contents)
        })
        .collect();

    a_files.sort_by(|x, y| x.0.cmp(&y.0));
    b_files.sort_by(|x, y| x.0.cmp(&y.0));

    assert_eq!(
        a_files.len(),
        b_files.len(),
        "different number of files: {} vs {}",
        a_files.len(),
        b_files.len()
    );

    for (a_entry, b_entry) in a_files.iter().zip(b_files.iter()) {
        assert_eq!(
            a_entry.0, b_entry.0,
            "filename mismatch: {:?} vs {:?}",
            a_entry.0, b_entry.0
        );
        assert_eq!(a_entry.1, b_entry.1, "content mismatch for {:?}", a_entry.0);
    }
}

#[test]
fn test_round_trip_simple() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("subdir")).unwrap();
    fs::write(source.join("hello.txt"), "Hello, World!").unwrap();
    fs::write(source.join("subdir/nested.txt"), "Nested file content").unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    assert!(archive.exists());
    assert!(archive.metadata().unwrap().len() > 0);

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_dirs_equal(&source, &extract_dir);
}

#[test]
fn test_round_trip_multiple_files() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for i in 0..20 {
        fs::write(
            source.join(format!("file_{i:03}.txt")),
            format!("Content of file {i}"),
        )
        .unwrap();
    }

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        1,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_dirs_equal(&source, &extract_dir);
}

#[test]
fn test_round_trip_nested_directories() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");

    for depth in 0..5 {
        let mut path = source.clone();
        for d in 0..=depth {
            path = path.join(format!("level_{d}"));
        }
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("file.txt"), format!("At depth {depth}")).unwrap();
    }

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_dirs_equal(&source, &extract_dir);
}

#[test]
fn test_round_trip_compression_levels() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Highly compressible data
    let data = "A".repeat(10000);
    fs::write(source.join("compressible.txt"), &data).unwrap();

    for level in [1, 6, 9] {
        let archive = tmp.path().join(format!("test_level_{level}.zip"));
        compress_directory(
            &source,
            &archive,
            level,
            CompressionMethod::default(),
            &NoProgress,
        )
        .unwrap();

        let extract_dir = tmp.path().join(format!("extracted_{level}"));
        extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

        assert_dirs_equal(&source, &extract_dir);
    }
}

#[test]
fn test_round_trip_preserves_content_exactly() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let contents = vec![
        ("empty.txt", vec![]),
        ("one_byte.bin", vec![42]),
        ("zeros.bin", vec![0; 1000]),
        ("ones.bin", vec![0xFF; 1000]),
        ("mixed.bin", (0..=255).collect()),
    ];

    for (name, data) in &contents {
        fs::write(source.join(name), data).unwrap();
    }

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    for (name, expected) in &contents {
        let actual = fs::read(extract_dir.join(name)).unwrap();
        assert_eq!(
            expected,
            &actual,
            "content mismatch for {name}: expected {} bytes, got {} bytes",
            expected.len(),
            actual.len()
        );
    }
}

#[test]
fn test_compress_overwrites_existing_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("out.zip");

    // First compression: a single file
    let source1 = tmp.path().join("source1");
    fs::create_dir_all(&source1).unwrap();
    fs::write(source1.join("a.txt"), "first").unwrap();
    compress_directory(
        &source1,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();
    assert!(archive.exists());

    // Second compression overwrites with different content
    let source2 = tmp.path().join("source2");
    fs::create_dir_all(&source2).unwrap();
    fs::write(source2.join("b.txt"), "second").unwrap();
    compress_directory(
        &source2,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Extract and verify we get the second archive's content
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();
    assert_dirs_equal(&source2, &extract_dir);
}

#[test]
fn test_extraction_overwrites_existing_files() {
    let tmp = tempfile::tempdir().unwrap();

    // Create first source with files a.txt and shared.txt
    let source1 = tmp.path().join("source1");
    fs::create_dir_all(&source1).unwrap();
    fs::write(source1.join("a.txt"), "only in archive 1").unwrap();
    fs::write(source1.join("shared.txt"), "original content").unwrap();

    let archive1 = tmp.path().join("archive1.zip");
    compress_directory(
        &source1,
        &archive1,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Create second source with files b.txt and shared.txt (different content)
    let source2 = tmp.path().join("source2");
    fs::create_dir_all(&source2).unwrap();
    fs::write(source2.join("b.txt"), "only in archive 2").unwrap();
    fs::write(source2.join("shared.txt"), "updated content").unwrap();

    let archive2 = tmp.path().join("archive2.zip");
    compress_directory(
        &source2,
        &archive2,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Extract archive1, then archive2 into the same directory
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive1, &extract_dir, &NoProgress).unwrap();
    extract_to_directory(&archive2, &extract_dir, &NoProgress).unwrap();

    // shared.txt should have the updated content from archive2
    assert_eq!(
        fs::read_to_string(extract_dir.join("shared.txt")).unwrap(),
        "updated content"
    );

    // a.txt should remain from the first extraction
    assert_eq!(
        fs::read_to_string(extract_dir.join("a.txt")).unwrap(),
        "only in archive 1"
    );

    // b.txt should be present from the second extraction
    assert_eq!(
        fs::read_to_string(extract_dir.join("b.txt")).unwrap(),
        "only in archive 2"
    );
}

#[test]
fn test_compress_overwrites_non_zip_file() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("out.zip");

    // Write arbitrary non-ZIP data to the output path
    fs::write(&archive, "this is not a zip file at all!").unwrap();
    assert!(archive.exists());

    // Compress over it
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("hello.txt"), "Hello!").unwrap();
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // The result should be a valid archive
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();
    assert_dirs_equal(&source, &extract_dir);
}
