use std::fs;
use std::io::Write;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

/// Test ZIP64 with >65,535 entries.
///
/// Creates an archive with 65,536 tiny files and verifies round-trip
/// and that the zip crate can read it.
///
/// Run with: cargo test -- --ignored test_zip64_many_entries
#[test]
#[ignore]
fn test_zip64_many_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let count: usize = 65_536;
    for i in 0..count {
        let subdir = source.join(format!("d{:03}", i / 1000));
        fs::create_dir_all(&subdir).unwrap();
        fs::write(subdir.join(format!("f{i:06}.txt")), format!("{i}")).unwrap();
    }

    let archive = tmp.path().join("many_entries.zip");
    compress_directory(
        &source,
        &archive,
        1,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Verify ripzip can extract its own ZIP64 archive
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    // Spot-check a few entries
    for i in [0, 1000, 32_768, 65_000, 65_535] {
        let subdir = format!("d{:03}", i / 1000);
        let content =
            fs::read_to_string(extract_dir.join(format!("{subdir}/f{i:06}.txt"))).unwrap();
        assert_eq!(content, format!("{i}"));
    }

    // Verify the zip crate can read it
    let file = fs::File::open(&archive).unwrap();
    let zip = zip::ZipArchive::new(file).unwrap();
    assert!(
        zip.len() >= count,
        "zip crate should see at least {count} entries, got {}",
        zip.len()
    );
}

/// Test that ripzip can extract a ZIP64 archive created by the zip crate with >65,535 entries.
///
/// Run with: cargo test -- --ignored test_zip64_zip_crate_many_entries_ripzip_extract
#[test]
#[ignore]
fn test_zip64_zip_crate_many_entries_ripzip_extract() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("zip64_from_zip_crate.zip");

    let count: usize = 65_536;

    {
        let file = fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);

        for i in 0..count {
            zip.start_file(format!("d{:03}/f{i:06}.txt", i / 1000), options)
                .unwrap();
            zip.write_all(format!("{i}").as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    // Extract with ripzip
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    // Spot-check
    for i in [0, 1000, 32_768, 65_000, 65_535] {
        let subdir = format!("d{:03}", i / 1000);
        let content =
            fs::read_to_string(extract_dir.join(format!("{subdir}/f{i:06}.txt"))).unwrap();
        assert_eq!(content, format!("{i}"));
    }
}

/// Test ZIP64 with enough data that central directory offset exceeds the 4GB marker.
///
/// This creates files totaling just over 4GB to trigger ZIP64 offset handling.
///
/// Run with: cargo test -- --ignored test_zip64_large_offset
#[test]
#[ignore]
fn test_zip64_large_offset() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Create 5 files of ~900MB each (total ~4.5GB) to push central dir offset past 4GB.
    // Use highly compressible data so the test doesn't take forever.
    let chunk = "A".repeat(1_000_000); // 1MB of 'A's
    for i in 0..5 {
        let path = source.join(format!("big_{i}.txt"));
        let mut file = fs::File::create(&path).unwrap();
        for _ in 0..900 {
            file.write_all(chunk.as_bytes()).unwrap();
        }
        file.flush().unwrap();
    }

    let archive = tmp.path().join("large_offset.zip");
    compress_directory(
        &source,
        &archive,
        1,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    // Verify ripzip can extract
    let extract_dir = tmp.path().join("extracted");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    for i in 0..5 {
        let meta = fs::metadata(extract_dir.join(format!("big_{i}.txt"))).unwrap();
        assert_eq!(meta.len(), 900_000_000, "file big_{i}.txt should be 900MB");
    }
}
