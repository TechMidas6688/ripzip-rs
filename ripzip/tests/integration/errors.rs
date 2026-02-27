use std::fs;

use ripzip::{CompressionMethod, NoProgress, RipzipError, compress_directory, extract_to_directory};

#[test]
fn test_compress_nonexistent_source() {
    let tmp = tempfile::tempdir().unwrap();
    let result = compress_directory(
        &tmp.path().join("nonexistent"),
        &tmp.path().join("out.zip"),
        6,
        CompressionMethod::default(),
        &NoProgress,
    );

    assert!(result.is_err());
    match result.unwrap_err() {
        RipzipError::SourceNotFound(p) => {
            assert!(p.to_string_lossy().contains("nonexistent"));
        }
        other => panic!("expected SourceNotFound, got: {other}"),
    }
}

#[test]
fn test_extract_nonexistent_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let result = extract_to_directory(
        &tmp.path().join("nonexistent.zip"),
        &tmp.path().join("out"),
        &NoProgress,
    );

    assert!(result.is_err());
    match result.unwrap_err() {
        RipzipError::SourceNotFound(p) => {
            assert!(p.to_string_lossy().contains("nonexistent.zip"));
        }
        other => panic!("expected SourceNotFound, got: {other}"),
    }
}

#[test]
fn test_extract_invalid_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let bad_archive = tmp.path().join("bad.zip");
    fs::write(&bad_archive, "this is not a zip file").unwrap();

    let result = extract_to_directory(
        &bad_archive,
        &tmp.path().join("out"),
        &NoProgress,
    );

    assert!(result.is_err());
    match result.unwrap_err() {
        RipzipError::InvalidArchive(_) => {}
        other => panic!("expected InvalidArchive, got: {other}"),
    }
}

#[test]
fn test_extract_truncated_archive() {
    let tmp = tempfile::tempdir().unwrap();

    // Create a valid archive first
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("file.txt"), "hello").unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(&source, &archive, 6, CompressionMethod::default(), &NoProgress).unwrap();

    // Truncate it
    let data = fs::read(&archive).unwrap();
    let truncated = tmp.path().join("truncated.zip");
    fs::write(&truncated, &data[..data.len() / 2]).unwrap();

    let result = extract_to_directory(
        &truncated,
        &tmp.path().join("out"),
        &NoProgress,
    );
    assert!(result.is_err());
}

#[test]
fn test_extract_empty_file() {
    let tmp = tempfile::tempdir().unwrap();
    let empty = tmp.path().join("empty.zip");
    fs::write(&empty, "").unwrap();

    let result = extract_to_directory(
        &empty,
        &tmp.path().join("out"),
        &NoProgress,
    );
    assert!(result.is_err());
}

#[test]
fn test_compress_file_not_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("not_a_dir.txt");
    fs::write(&file, "hello").unwrap();

    let result = compress_directory(
        &file,
        &tmp.path().join("out.zip"),
        6,
        CompressionMethod::default(),
        &NoProgress,
    );
    assert!(result.is_err());
}

#[test]
fn test_compress_output_parent_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("file.txt"), "hello").unwrap();

    let result = compress_directory(
        &source,
        &tmp.path().join("nonexistent_dir/out.zip"),
        6,
        CompressionMethod::default(),
        &NoProgress,
    );
    assert!(result.is_err());
}
