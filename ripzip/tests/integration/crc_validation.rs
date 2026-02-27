use std::fs;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

#[test]
fn test_tampered_archive_detected() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("data.txt"),
        "Important data that must not be corrupted",
    )
    .unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Tamper with the compressed data (flip some bytes in the middle)
    let mut data = fs::read(&archive).unwrap();
    let mid = data.len() / 2;
    if mid + 5 < data.len() {
        for i in 0..5 {
            data[mid + i] ^= 0xFF;
        }
    }

    let tampered = tmp.path().join("tampered.zip");
    fs::write(&tampered, &data).unwrap();

    let result = extract_to_directory(&tampered, &tmp.path().join("extracted"), &NoProgress);

    // Should fail with either CRC mismatch or decompression error
    assert!(result.is_err(), "tampered archive should fail extraction");
}

#[test]
fn test_crc_for_stored_files() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Use random data that won't compress (will be stored)
    use rand::RngExt as _;
    let mut rng = rand::rng();
    let data: Vec<u8> = (0..1000).map(|_| rng.random()).collect();
    fs::write(source.join("random.bin"), &data).unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Verify it extracts correctly
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let extracted = fs::read(extract_dir.join("random.bin")).unwrap();
    assert_eq!(data, extracted);
}

#[test]
fn test_crc_for_deflated_files() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Highly compressible data (will definitely be deflated)
    let data = "AAAA".repeat(10_000);
    fs::write(source.join("compressible.txt"), &data).unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Verify it extracts correctly
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_eq!(
        fs::read_to_string(extract_dir.join("compressible.txt")).unwrap(),
        data
    );
}

#[test]
fn test_empty_file_crc_valid() {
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
fn test_multiple_files_all_crc_checked() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for i in 0..20 {
        fs::write(
            source.join(format!("file_{i:03}.txt")),
            format!("Content {i}"),
        )
        .unwrap();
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

    for i in 0..20 {
        let content = fs::read_to_string(extract_dir.join(format!("file_{i:03}.txt"))).unwrap();
        assert_eq!(content, format!("Content {i}"));
    }
}
