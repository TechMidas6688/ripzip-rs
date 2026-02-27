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

/// Test that archives with prepended data (e.g. self-extracting ZIPs) can be extracted.
#[test]
fn test_prepended_data_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let clean_archive = tmp.path().join("clean.zip");

    // Create a normal archive with the zip crate
    {
        let file = fs::File::create(&clean_archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("hello.txt", options).unwrap();
        zip.write_all(b"Hello from prepended archive!").unwrap();
        zip.start_file("data/numbers.txt", options).unwrap();
        zip.write_all(b"1 2 3").unwrap();
        zip.finish().unwrap();
    }

    // Prepend arbitrary bytes (simulating a self-extracting stub)
    let zip_data = fs::read(&clean_archive).unwrap();
    let prepend = b"#!/bin/sh\n# SFX stub\nexit 0\n";
    let mut sfx = Vec::with_capacity(prepend.len() + zip_data.len());
    sfx.extend_from_slice(prepend);
    sfx.extend_from_slice(&zip_data);

    let sfx_archive = tmp.path().join("sfx.zip");
    fs::write(&sfx_archive, &sfx).unwrap();

    // ripzip should still be able to extract it
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&sfx_archive, &extract_dir, &NoProgress).unwrap();

    assert_eq!(
        fs::read_to_string(extract_dir.join("hello.txt")).unwrap(),
        "Hello from prepended archive!"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.join("data/numbers.txt")).unwrap(),
        "1 2 3"
    );
}

/// Test that archives using data descriptors (bit 3 of flags) are extracted correctly.
/// ripzip reads sizes from the central directory, not local headers, so data descriptors
/// should be transparent.
#[test]
fn test_data_descriptor_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("datadesc.zip");

    // Create a normal archive, then patch the local file header to simulate a
    // data descriptor entry: set bit 3 of the general purpose flags and zero
    // out CRC/sizes in the local header.  The central directory retains the
    // correct values, which is what ripzip uses.
    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("streamed.txt", options).unwrap();
        zip.write_all(b"Data descriptor content").unwrap();
        zip.finish().unwrap();
    }

    // Patch the local file header:
    // - Offset 6-7: general purpose bit flag → set bit 3
    // - Offset 14-17: CRC-32 → zero
    // - Offset 18-21: compressed size → zero
    // - Offset 22-25: uncompressed size → zero
    let mut data = fs::read(&archive).unwrap();
    // Verify local file header signature
    assert_eq!(&data[0..4], &[0x50, 0x4b, 0x03, 0x04]);
    data[6] |= 0x08; // set bit 3 of general purpose bit flag
    data[14..18].copy_from_slice(&[0; 4]); // zero CRC
    data[18..22].copy_from_slice(&[0; 4]); // zero compressed size
    data[22..26].copy_from_slice(&[0; 4]); // zero uncompressed size
    fs::write(&archive, &data).unwrap();

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    assert_eq!(
        fs::read_to_string(extract_dir.join("streamed.txt")).unwrap(),
        "Data descriptor content"
    );
}

/// Test that ZIP entries with Unix symlink attributes are extracted as regular
/// files (containing the literal target bytes), NOT as OS symlinks.
#[test]
fn test_symlink_entry_extracted_as_regular_file() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("symlink.zip");

    // Build a minimal ZIP by hand with symlink external attributes.
    // Unix symlink mode = 0o120777, stored in upper 16 bits of external_attributes.
    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);

        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o120777);

        zip.start_file("link.txt", options).unwrap();
        zip.write_all(b"/etc/passwd").unwrap();
        zip.finish().unwrap();
    }

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let path = extract_dir.join("link.txt");

    // Must be a regular file, not a symlink
    let meta = fs::symlink_metadata(&path).unwrap();
    assert!(
        meta.is_file(),
        "symlink entry should be extracted as a regular file"
    );

    // Content should be the literal symlink target bytes
    assert_eq!(fs::read_to_string(&path).unwrap(), "/etc/passwd");
}

/// Test that Unix file permissions are preserved during extraction.
#[cfg(unix)]
#[test]
fn test_unix_permissions_preserved() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("perms.zip");

    // Create archive with specific Unix permissions
    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);

        let opts_exec = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o755);
        zip.start_file("script.sh", opts_exec).unwrap();
        zip.write_all(b"#!/bin/sh\necho hello").unwrap();

        let opts_readonly = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o444);
        zip.start_file("readonly.txt", opts_readonly).unwrap();
        zip.write_all(b"read only").unwrap();

        zip.finish().unwrap();
    }

    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let script_perms = fs::metadata(extract_dir.join("script.sh"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(script_perms, 0o755, "script.sh should have 755 permissions");

    let readonly_perms = fs::metadata(extract_dir.join("readonly.txt"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        readonly_perms, 0o444,
        "readonly.txt should have 444 permissions"
    );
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
