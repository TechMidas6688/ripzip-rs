use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};
use std::fs;

#[test]
fn test_deep_nesting_50_levels() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");

    let mut deep_path = source.clone();
    for i in 0..50 {
        deep_path = deep_path.join(format!("d{i}"));
    }
    fs::create_dir_all(&deep_path).unwrap();
    fs::write(deep_path.join("deep.txt"), "very deep").unwrap();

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

    let mut check_path = extract_dir.clone();
    for i in 0..50 {
        check_path = check_path.join(format!("d{i}"));
    }
    assert_eq!(
        fs::read_to_string(check_path.join("deep.txt")).unwrap(),
        "very deep"
    );
}

#[test]
fn test_many_files_in_one_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let flat_dir = source.join("flat");
    fs::create_dir_all(&flat_dir).unwrap();

    for i in 0..500 {
        fs::write(flat_dir.join(format!("f{i:04}.txt")), format!("{i}")).unwrap();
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

    for i in 0..500 {
        let content = fs::read_to_string(extract_dir.join(format!("flat/f{i:04}.txt"))).unwrap();
        assert_eq!(content, format!("{i}"));
    }
}

#[test]
fn test_wide_directory_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");

    // 10 dirs, each with 10 subdirs, each with a file
    for i in 0..10 {
        for j in 0..10 {
            let dir = source.join(format!("dir_{i}/sub_{j}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("file.txt"), format!("{i}_{j}")).unwrap();
        }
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
        for j in 0..10 {
            let content =
                fs::read_to_string(extract_dir.join(format!("dir_{i}/sub_{j}/file.txt"))).unwrap();
            assert_eq!(content, format!("{i}_{j}"));
        }
    }
}

#[test]
fn test_long_path() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");

    // Create a path with long directory names — tests Windows long path support
    let mut path = source.clone();
    for i in 0..10 {
        path = path.join(format!("directory_with_a_longer_name_{i:02}"));
    }
    // Use \\?\ prefix on Windows for long paths
    let long_path = ripzip::fs_utils::to_long_path(&path);
    fs::create_dir_all(&long_path).unwrap();
    fs::write(long_path.join("file.txt"), "long path content").unwrap();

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

    let mut check_path = extract_dir;
    for i in 0..10 {
        check_path = check_path.join(format!("directory_with_a_longer_name_{i:02}"));
    }
    let long_check = ripzip::fs_utils::to_long_path(&check_path);
    assert_eq!(
        fs::read_to_string(long_check.join("file.txt")).unwrap(),
        "long path content"
    );
}

/// Path that is guaranteed to exceed 260 characters (Windows MAX_PATH).
/// Uses 40-char directory names nested 8 deep => ~320 chars of relative path
/// plus the temp dir prefix => well over 360 total.
#[test]
fn test_path_exceeds_max_path_260() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("s");

    // Each segment is 40 chars (base) + 1 digit = 41. 8 segments + separators
    // = 8*41 + 7 = 335 chars of relative path. Total will be ~390+ chars.
    let segment = "abcdefghijklmnopqrstuvwxyz_01234567890__";

    let mut rel_path = source.clone();
    for i in 0..8 {
        rel_path = rel_path.join(format!("{segment}{i}"));
    }

    let total_len = rel_path.to_string_lossy().len();
    assert!(
        total_len > 260,
        "test setup: path should exceed 260, got {total_len}"
    );

    let long_path = ripzip::fs_utils::to_long_path(&rel_path);
    fs::create_dir_all(&long_path).unwrap();

    // Create several files at this extreme depth
    for i in 0..5 {
        let file_path = long_path.join(format!("file_{i}.txt"));
        fs::write(&file_path, format!("deep content {i}")).unwrap();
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

    let extract_dir = tmp.path().join("e");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    // Rebuild the deep path under the extraction dir
    let mut check_path = extract_dir.clone();
    for i in 0..8 {
        check_path = check_path.join(format!("{segment}{i}"));
    }
    let long_check = ripzip::fs_utils::to_long_path(&check_path);

    for i in 0..5 {
        let content = fs::read_to_string(long_check.join(format!("file_{i}.txt"))).unwrap();
        assert_eq!(content, format!("deep content {i}"));
    }
}

/// Path that pushes well past 500 characters — deep nesting with verbose names.
/// This catches off-by-one bugs where 260 barely works but longer paths don't.
#[test]
fn test_path_exceeds_500_chars() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("s");

    // 50-char segments, 12 levels deep => 12*50 + 11 separators = 611 relative chars
    let segment = "this_is_a_really_long_directory_name_for_testing__";
    assert_eq!(segment.len(), 50);

    let mut rel_path = source.clone();
    for i in 0..12 {
        rel_path = rel_path.join(format!("{i:02}_{segment}"));
    }

    let total_len = rel_path.to_string_lossy().len();
    assert!(
        total_len > 500,
        "test setup: path should exceed 500, got {total_len}"
    );

    let long_path = ripzip::fs_utils::to_long_path(&rel_path);
    fs::create_dir_all(&long_path).unwrap();

    // Write a file with a longish name too
    let long_filename = format!("{}.dat", "x".repeat(100));
    let file_at_depth = long_path.join(&long_filename);
    fs::write(&file_at_depth, "payload").unwrap();

    let file_total = file_at_depth.to_string_lossy().len();
    assert!(
        file_total > 600,
        "test setup: file path should exceed 600, got {file_total}"
    );

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    let extract_dir = tmp.path().join("e");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    let mut check_path = extract_dir.clone();
    for i in 0..12 {
        check_path = check_path.join(format!("{i:02}_{segment}"));
    }
    let long_check = ripzip::fs_utils::to_long_path(&check_path);
    let content = fs::read_to_string(long_check.join(&long_filename)).unwrap();
    assert_eq!(content, "payload");
}

/// Multiple files scattered at different depths, all exceeding MAX_PATH.
/// Ensures parallel extraction handles long paths across many workers.
#[test]
fn test_many_files_at_long_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("s");

    let seg = "long_directory_name_padding_xxxxxxxxxx"; // 38 chars

    // Create files at depths 5, 6, 7, 8 — all > 260 with the temp prefix
    let mut expected: Vec<(String, String)> = Vec::new();

    for depth in 5..=8 {
        let mut dir = source.clone();
        let mut rel_parts = Vec::new();
        for d in 0..depth {
            let part = format!("{seg}_{d:02}");
            rel_parts.push(part.clone());
            dir = dir.join(&part);
        }

        let long_dir = ripzip::fs_utils::to_long_path(&dir);
        fs::create_dir_all(&long_dir).unwrap();

        for f in 0..10 {
            let fname = format!("f{depth}_{f}.txt");
            let content = format!("depth={depth} file={f}");
            fs::write(long_dir.join(&fname), &content).unwrap();

            let rel = format!("{}/{fname}", rel_parts.join("/"));
            expected.push((rel, content));
        }
    }

    assert!(
        expected.len() == 40,
        "should have 40 files, got {}",
        expected.len()
    );

    let archive = tmp.path().join("test.zip");
    compress_directory(
        &source,
        &archive,
        1,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    let extract_dir = tmp.path().join("e");
    extract_to_directory(&archive, &extract_dir, &NoProgress).unwrap();

    for (rel, content) in &expected {
        let full = extract_dir.join(rel);
        let long_full = ripzip::fs_utils::to_long_path(&full);
        let actual = fs::read_to_string(&long_full).unwrap_or_else(|e| {
            panic!(
                "failed to read {}: {e} (len={})",
                long_full.display(),
                long_full.to_string_lossy().len()
            )
        });
        assert_eq!(&actual, content, "mismatch at {rel}");
    }
}
