use std::fs;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

#[test]
fn test_empty_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("empty_source");
    fs::create_dir_all(&source).unwrap();

    let archive = tmp.path().join("empty.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    assert!(archive.exists());

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();
    assert!(extract_dir.exists());
}

#[test]
fn test_empty_file() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("empty.txt"), "").unwrap();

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

    let content = fs::read(extract_dir.join("empty.txt")).unwrap();
    assert!(content.is_empty());
}

#[test]
fn test_single_byte_file() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("one.bin"), &[42u8]).unwrap();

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

    let content = fs::read(extract_dir.join("one.bin")).unwrap();
    assert_eq!(content, vec![42u8]);
}

#[test]
fn test_empty_subdirectories() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("a/b/c")).unwrap();
    fs::create_dir_all(source.join("d")).unwrap();
    // Only one file
    fs::write(source.join("a/file.txt"), "content").unwrap();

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

    assert!(extract_dir.join("a/b/c").is_dir());
    assert!(extract_dir.join("d").is_dir());
    assert_eq!(
        fs::read_to_string(extract_dir.join("a/file.txt")).unwrap(),
        "content"
    );
}

#[test]
fn test_multiple_empty_files() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for i in 0..10 {
        fs::write(source.join(format!("empty_{i}.txt")), "").unwrap();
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

    for i in 0..10 {
        let content = fs::read(extract_dir.join(format!("empty_{i}.txt"))).unwrap();
        assert!(content.is_empty(), "empty_{i}.txt should be empty");
    }
}
