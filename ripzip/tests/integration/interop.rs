use std::fs;
use std::io::Write;

use ripzip::{NoProgress, compress_directory, extract_to_directory};

/// Test that archives created by ripzip can be read by the `zip` crate.
#[test]
fn test_ripzip_archive_readable_by_zip_crate() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("subdir")).unwrap();
    fs::write(source.join("hello.txt"), "Hello from ripzip!").unwrap();
    fs::write(source.join("subdir/nested.txt"), "Nested content").unwrap();

    let archive = tmp.path().join("test.zip");
    compress_directory(&source, &archive, 6, &NoProgress).unwrap();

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

        let options =
            zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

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
    compress_directory(&extracted1, &archive2, 6, &NoProgress).unwrap();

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
