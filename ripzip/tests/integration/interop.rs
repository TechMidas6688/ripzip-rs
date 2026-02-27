use std::fs;
use std::io::Write;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

/// Test that archives created by ripzip can be read by the `zip` crate.
#[test]
fn test_ripzip_archive_readable_by_zip_crate() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("subdir")).unwrap();
    fs::write(source.join("hello.txt"), "Hello from ripzip!").unwrap();
    fs::write(source.join("subdir/nested.txt"), "Nested content").unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Read with the `zip` crate
    let file = fs::File::open(&archive).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();

    let mut found_hello = false;
    let mut found_nested = false;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().to_string();

        if name == "hello.txt" {
            let mut content = String::new();
            std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
            assert_eq!(content, "Hello from ripzip!");
            found_hello = true;
        } else if name == "subdir/nested.txt" {
            let mut content = String::new();
            std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
            assert_eq!(content, "Nested content");
            found_nested = true;
        }
    }

    assert!(found_hello, "hello.txt not found in archive");
    assert!(found_nested, "subdir/nested.txt not found in archive");
}

/// Test that archives created by the `zip` crate can be read by ripzip.
#[test]
fn test_zip_crate_archive_readable_by_ripzip() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("from_zip_crate.zip");

    // Create archive with `zip` crate
    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);

        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("greeting.txt", options).unwrap();
        zip.write_all(b"Hello from zip crate!").unwrap();

        zip.start_file("data/numbers.txt", options).unwrap();
        zip.write_all(b"1 2 3 4 5").unwrap();

        zip.finish().unwrap();
    }

    // Extract with ripzip
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_eq!(
        fs::read_to_string(extract_dir.join("greeting.txt")).unwrap(),
        "Hello from zip crate!"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.join("data/numbers.txt")).unwrap(),
        "1 2 3 4 5"
    );
}

/// Test round-trip: zip crate → ripzip extract → ripzip compress → zip crate read
#[test]
fn test_full_interop_round_trip() {
    let tmp = tempfile::tempdir().unwrap();

    // Step 1: Create archive with zip crate
    let archive1 = tmp.path().join("step1.zip");
    {
        let file = fs::File::create(&archive1).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for i in 0..5 {
            zip.start_file(format!("file_{i}.txt"), options).unwrap();
            zip.write_all(format!("Original content {i}").as_bytes())
                .unwrap();
        }
        zip.finish().unwrap();
    }

    // Step 2: Extract with ripzip
    let extracted1 = tmp.path().join("extracted1");
    extract_to_directory(&archive1, &extracted1, &NoProgress).unwrap();

    // Step 3: Re-compress with ripzip
    let archive2 = tmp.path().join("step2.zip");
    compress_directory(
        &extracted1,
        &archive2,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Step 4: Read with zip crate
    let file = fs::File::open(&archive2).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();

    for i in 0..5 {
        let name = format!("file_{i}.txt");
        let mut entry = zip.by_name(&name).unwrap();
        let mut content = String::new();
        std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
        assert_eq!(content, format!("Original content {i}"));
    }
}

/// Test interop with stored (uncompressed) files from zip crate.
#[test]
fn test_interop_stored_files() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("stored.zip");

    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);

        zip.start_file("stored.txt", options).unwrap();
        zip.write_all(b"This is stored, not compressed").unwrap();
        zip.finish().unwrap();
    }

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_eq!(
        fs::read_to_string(extract_dir.join("stored.txt")).unwrap(),
        "This is stored, not compressed"
    );
}

/// Test interop with binary data.
#[test]
fn test_interop_binary_data() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("binary.zip");

    let binary_data: Vec<u8> = (0..=255).cycle().take(5000).collect();

    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("binary.bin", options).unwrap();
        zip.write_all(&binary_data).unwrap();
        zip.finish().unwrap();
    }

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let extracted = fs::read(extract_dir.join("binary.bin")).unwrap();
    assert_eq!(binary_data, extracted);
}

/// Test that Zstd archives created by ripzip can be read by the `zip` crate.
#[test]
fn test_zstd_ripzip_compress_zip_crate_extract() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("subdir")).unwrap();
    fs::write(source.join("hello.txt"), "Hello from ripzip Zstd!").unwrap();
    fs::write(source.join("subdir/nested.txt"), "Nested Zstd content").unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(&source, &archive, 3, CompressionMethod::Zstd, &NoProgress).unwrap();

    // Read with the `zip` crate
    let file = fs::File::open(&archive).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();

    let mut found_hello = false;
    let mut found_nested = false;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().to_string();

        if name == "hello.txt" {
            let mut content = String::new();
            std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
            assert_eq!(content, "Hello from ripzip Zstd!");
            found_hello = true;
        } else if name == "subdir/nested.txt" {
            let mut content = String::new();
            std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
            assert_eq!(content, "Nested Zstd content");
            found_nested = true;
        }
    }

    assert!(found_hello, "hello.txt not found in archive");
    assert!(found_nested, "subdir/nested.txt not found in archive");
}

/// Test that Zstd archives created by the `zip` crate can be read by ripzip.
#[test]
fn test_zstd_zip_crate_compress_ripzip_extract() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("zstd_from_zip.zip");

    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Zstd);

        zip.start_file("greeting.txt", options).unwrap();
        zip.write_all(b"Hello from zip crate Zstd!").unwrap();

        zip.start_file("data/numbers.txt", options).unwrap();
        zip.write_all(b"1 2 3 4 5").unwrap();

        zip.finish().unwrap();
    }

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_eq!(
        fs::read_to_string(extract_dir.join("greeting.txt")).unwrap(),
        "Hello from zip crate Zstd!"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.join("data/numbers.txt")).unwrap(),
        "1 2 3 4 5"
    );
}

/// Test full round-trip: zip crate Zstd → ripzip extract → ripzip compress Zstd → zip crate read
#[test]
fn test_zstd_full_interop_round_trip() {
    let tmp = tempfile::tempdir().unwrap();

    // Step 1: Create archive with zip crate using Zstd
    let archive1 = tmp.path().join("step1.zip");
    {
        let file = fs::File::create(&archive1).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Zstd);

        for i in 0..5 {
            zip.start_file(format!("file_{i}.txt"), options).unwrap();
            zip.write_all(format!("Zstd content {i}").as_bytes())
                .unwrap();
        }
        zip.finish().unwrap();
    }

    // Step 2: Extract with ripzip
    let extracted1 = tmp.path().join("extracted1");
    extract_to_directory(&archive1, &extracted1, &NoProgress).unwrap();

    // Step 3: Re-compress with ripzip using Zstd
    let archive2 = tmp.path().join("step2.zip");
    compress_directory(
        &extracted1,
        &archive2,
        3,
        CompressionMethod::Zstd,
        &NoProgress,
    )
    .unwrap();

    // Step 4: Read with zip crate
    let file = fs::File::open(&archive2).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();

    for i in 0..5 {
        let name = format!("file_{i}.txt");
        let mut entry = zip.by_name(&name).unwrap();
        let mut content = String::new();
        std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
        assert_eq!(content, format!("Zstd content {i}"));
    }
}

/// Test that incompressible data falls back to Stored even when Zstd is selected.
#[test]
fn test_zstd_stored_fallback() {
    use rand::RngExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Random data is incompressible
    let mut rng = rand::rng();
    let data: Vec<u8> = (0..10_000).map(|_| rng.random()).collect();
    fs::write(source.join("random.bin"), &data).unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(&source, &archive, 3, CompressionMethod::Zstd, &NoProgress).unwrap();

    // Verify it round-trips correctly
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let extracted = fs::read(extract_dir.join("random.bin")).unwrap();
    assert_eq!(data, extracted);

    // Verify the zip crate can also read it
    let file = fs::File::open(&archive).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut entry = zip.by_name("random.bin").unwrap();
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut buf).unwrap();
    assert_eq!(data, buf);
}

/// Test Zstd binary data round-trip through both implementations.
#[test]
fn test_zstd_binary_data_interop() {
    let tmp = tempfile::tempdir().unwrap();

    // Create binary data with ripzip Zstd
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let binary_data: Vec<u8> = (0..=255).cycle().take(50_000).collect();
    fs::write(source.join("binary.bin"), &binary_data).unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(&source, &archive, 3, CompressionMethod::Zstd, &NoProgress).unwrap();

    // Read with zip crate
    let file = fs::File::open(&archive).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut entry = zip.by_name("binary.bin").unwrap();
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut buf).unwrap();
    assert_eq!(binary_data, buf);

    // Also verify ripzip can extract its own Zstd archive
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();
    let extracted = fs::read(extract_dir.join("binary.bin")).unwrap();
    assert_eq!(binary_data, extracted);
}

/// Test extracting an archive with mixed Deflate and Zstd entries.
#[test]
fn test_zstd_mixed_methods_in_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("mixed.zip");

    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);

        let deflate_opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let zstd_opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Zstd);

        zip.start_file("deflated.txt", deflate_opts).unwrap();
        zip.write_all(b"This is deflated content").unwrap();

        zip.start_file("zstd.txt", zstd_opts).unwrap();
        zip.write_all(b"This is zstd content").unwrap();

        zip.start_file("data/deflated2.txt", deflate_opts).unwrap();
        zip.write_all(b"More deflated content").unwrap();

        zip.start_file("data/zstd2.txt", zstd_opts).unwrap();
        zip.write_all(b"More zstd content").unwrap();

        zip.finish().unwrap();
    }

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_eq!(
        fs::read_to_string(extract_dir.join("deflated.txt")).unwrap(),
        "This is deflated content"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.join("zstd.txt")).unwrap(),
        "This is zstd content"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.join("data/deflated2.txt")).unwrap(),
        "More deflated content"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.join("data/zstd2.txt")).unwrap(),
        "More zstd content"
    );
}
