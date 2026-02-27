use std::fs;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

#[test]
fn test_all_256_byte_values() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let data: Vec<u8> = (0..=255).collect();
    fs::write(source.join("all_bytes.bin"), &data).unwrap();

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

    let extracted = fs::read(extract_dir.join("all_bytes.bin")).unwrap();
    assert_eq!(data, extracted);
}

#[test]
fn test_null_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let data = vec![0u8; 1000];
    fs::write(source.join("nulls.bin"), &data).unwrap();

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

    let extracted = fs::read(extract_dir.join("nulls.bin")).unwrap();
    assert_eq!(data, extracted);
}

#[test]
fn test_repeated_byte_patterns() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for byte_val in [0u8, 1, 127, 128, 254, 255] {
        let data = vec![byte_val; 10_000];
        fs::write(source.join(format!("byte_{byte_val:03}.bin")), &data).unwrap();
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

    for byte_val in [0u8, 1, 127, 128, 254, 255] {
        let original = fs::read(source.join(format!("byte_{byte_val:03}.bin"))).unwrap();
        let extracted = fs::read(extract_dir.join(format!("byte_{byte_val:03}.bin"))).unwrap();
        assert_eq!(original, extracted, "mismatch for byte value {byte_val}");
    }
}

#[test]
fn test_random_binary_data() {
    use rand::RngExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let mut rng = rand::rng();
    for i in 0..5 {
        let size: usize = rng.random_range(100..50_000);
        let data: Vec<u8> = (0..size).map(|_| rng.random()).collect();
        fs::write(source.join(format!("random_{i}.bin")), &data).unwrap();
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

    for i in 0..5 {
        let original = fs::read(source.join(format!("random_{i}.bin"))).unwrap();
        let extracted = fs::read(extract_dir.join(format!("random_{i}.bin"))).unwrap();
        assert_eq!(
            original,
            extracted,
            "mismatch for random_{i}.bin ({} bytes)",
            original.len()
        );
    }
}

#[test]
fn test_binary_with_zip_like_signatures() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Data that contains ZIP signature bytes
    let mut data = Vec::new();
    data.extend_from_slice(b"PK\x03\x04"); // local header signature
    data.extend_from_slice(b"PK\x01\x02"); // central dir signature
    data.extend_from_slice(b"PK\x05\x06"); // EOCD signature
    data.extend_from_slice(&[0u8; 100]);

    fs::write(source.join("tricky.bin"), &data).unwrap();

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

    let extracted = fs::read(extract_dir.join("tricky.bin")).unwrap();
    assert_eq!(data, extracted);
}
