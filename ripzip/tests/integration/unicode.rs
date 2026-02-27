use std::fs;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

#[test]
fn test_unicode_filenames() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let names = vec![
        "café.txt",
        "日本語.txt",
        "emoji_🎉.txt",
        "ñoño.txt",
        "Ü-Ö-Ä.txt",
    ];

    for name in &names {
        fs::write(source.join(name), format!("Content of {name}")).unwrap();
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

    for name in &names {
        let content = fs::read_to_string(extract_dir.join(name)).unwrap();
        assert_eq!(content, format!("Content of {name}"));
    }
}

#[test]
fn test_unicode_directory_names() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let unicode_dir = source.join("目录");
    fs::create_dir_all(&unicode_dir).unwrap();
    fs::write(unicode_dir.join("文件.txt"), "中文内容").unwrap();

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

    let content = fs::read_to_string(extract_dir.join("目录/文件.txt")).unwrap();
    assert_eq!(content, "中文内容");
}

#[test]
fn test_spaces_in_filenames() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("my dir")).unwrap();
    fs::write(source.join("my dir/my file.txt"), "spaced content").unwrap();
    fs::write(source.join("  leading.txt"), "leading spaces").unwrap();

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

    assert_eq!(
        fs::read_to_string(extract_dir.join("my dir/my file.txt")).unwrap(),
        "spaced content"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.join("  leading.txt")).unwrap(),
        "leading spaces"
    );
}

#[test]
fn test_long_filenames() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // 200-character filename
    let long_name = format!("{}.txt", "a".repeat(196));
    fs::write(source.join(&long_name), "long name content").unwrap();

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

    assert_eq!(
        fs::read_to_string(extract_dir.join(&long_name)).unwrap(),
        "long name content"
    );
}

#[test]
fn test_special_characters_in_names() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    // Characters that are safe in filenames but could be tricky
    let names = vec![
        "file-with-dashes.txt",
        "file_with_underscores.txt",
        "file.multiple.dots.txt",
        "(parentheses).txt",
        "[brackets].txt",
        "file+plus.txt",
        "file=equals.txt",
        "file@at.txt",
        "file#hash.txt",
    ];

    for name in &names {
        fs::write(source.join(name), format!("Content of {name}")).unwrap();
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

    for name in &names {
        let content = fs::read_to_string(extract_dir.join(name)).unwrap();
        assert_eq!(content, format!("Content of {name}"));
    }
}
