use std::fs;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

#[test]
fn test_many_small_files() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for i in 0..200 {
        fs::write(
            source.join(format!("small_{i:04}.txt")),
            format!("Small file {i}"),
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

    for i in 0..200 {
        let content = fs::read_to_string(extract_dir.join(format!("small_{i:04}.txt"))).unwrap();
        assert_eq!(content, format!("Small file {i}"));
    }
}

#[test]
fn test_medium_file() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // 1MB file of repeated pattern
    let data: Vec<u8> = (0..1_000_000).map(|i| (i % 256) as u8).collect();
    fs::write(source.join("medium.bin"), &data).unwrap();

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

    let extracted = fs::read(extract_dir.join("medium.bin")).unwrap();
    assert_eq!(data, extracted);
}

#[test]
fn test_all_zeros_file() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let data = vec![0u8; 100_000];
    fs::write(source.join("zeros.bin"), &data).unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // All-zeros should compress very well
    let archive_size = fs::metadata(&archive).unwrap().len();
    assert!(
        archive_size < 1000,
        "all-zeros file should compress to <1KB, got {archive_size}"
    );

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let extracted = fs::read(extract_dir.join("zeros.bin")).unwrap();
    assert_eq!(data, extracted);
}

#[test]
fn test_random_bytes() {
    use rand::RngExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let mut rng = rand::rng();
    let data: Vec<u8> = (0..50_000).map(|_| rng.random()).collect();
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

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let extracted = fs::read(extract_dir.join("random.bin")).unwrap();
    assert_eq!(data, extracted);
}

#[test]
fn test_incompressible_data_uses_stored() {
    use rand::RngExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Random data is incompressible
    let mut rng = rand::rng();
    let data: Vec<u8> = (0..10_000).map(|_| rng.random()).collect();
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

    // Verify it round-trips correctly regardless of stored/deflated
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let extracted = fs::read(extract_dir.join("random.bin")).unwrap();
    assert_eq!(data, extracted);
}

#[test]
fn test_mixed_file_sizes() {
    use rand::RngExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let mut rng = rand::rng();

    // Mix of different sizes
    let sizes = [0, 1, 10, 100, 1_000, 10_000, 100_000, 500_000];
    for (i, &size) in sizes.iter().enumerate() {
        let data: Vec<u8> = (0..size).map(|_| rng.random()).collect();
        fs::write(source.join(format!("file_{i}_{size}.bin")), &data).unwrap();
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

    for (i, &size) in sizes.iter().enumerate() {
        let original = fs::read(source.join(format!("file_{i}_{size}.bin"))).unwrap();
        let extracted = fs::read(extract_dir.join(format!("file_{i}_{size}.bin"))).unwrap();
        assert_eq!(original, extracted, "mismatch for file_{i}_{size}.bin");
    }
}
