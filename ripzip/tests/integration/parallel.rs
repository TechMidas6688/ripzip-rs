use std::fs;

use ripzip::{compress_directory, extract_to_directory, CompressionMethod, NoProgress};

#[test]
fn test_deterministic_output() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for i in 0..50 {
        fs::write(
            source.join(format!("file_{i:03}.txt")),
            format!("Content for file number {i}"),
        )
        .unwrap();
    }

    let archive1 = tmp.path().join("test1.zip");
    let archive2 = tmp.path().join("test2.zip");

    compress_directory(
        &source,
        &archive1,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();
    compress_directory(
        &source,
        &archive2,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    let data1 = fs::read(&archive1).unwrap();
    let data2 = fs::read(&archive2).unwrap();

    assert_eq!(
        data1, data2,
        "two compressions should produce identical output"
    );
}

#[test]
fn test_concurrent_compress_calls() {
    use std::thread;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("data.txt"), "shared source content").unwrap();

    let handles: Vec<_> = (0..4)
        .map(|i| {
            let src = source.clone();
            let out = tmp.path().join(format!("out_{i}.zip"));
            thread::spawn(move || {
                compress_directory(&src, &out, 6, CompressionMethod::default(), &NoProgress)
                    .unwrap();
                out
            })
        })
        .collect();

    let archives: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();

    // All should produce identical output
    let reference = fs::read(&archives[0]).unwrap();
    for archive in &archives[1..] {
        let data = fs::read(archive).unwrap();
        assert_eq!(reference, data);
    }
}

#[test]
fn test_concurrent_extract_calls() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    for i in 0..10 {
        fs::write(source.join(format!("f{i}.txt")), format!("content {i}")).unwrap();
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

    let handles: Vec<_> = (0..4)
        .map(|i| {
            let arc = archive.clone();
            let out = tmp.path().join(format!("extract_{i}"));
            std::thread::spawn(move || {
                extract_to_directory(&arc, &out, &NoProgress).unwrap();
                out
            })
        })
        .collect();

    let dirs: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();

    // All should contain the same files
    for dir in &dirs {
        for i in 0..10 {
            let content = fs::read_to_string(dir.join(format!("f{i}.txt"))).unwrap();
            assert_eq!(content, format!("content {i}"));
        }
    }
}

#[test]
fn test_parallel_with_mixed_sizes() {
    use rand::RngExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();

    let mut rng = rand::rng();
    let mut expected = Vec::new();
    for i in 0..30 {
        let size = if i % 3 == 0 {
            rng.random_range(0..10)
        } else if i % 3 == 1 {
            rng.random_range(100..1000)
        } else {
            rng.random_range(10_000..100_000)
        };
        let data: Vec<u8> = (0..size).map(|_| rng.random()).collect();
        let name = format!("mixed_{i:03}.bin");
        fs::write(source.join(&name), &data).unwrap();
        expected.push((name, data));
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

    for (name, data) in &expected {
        let extracted = fs::read(extract_dir.join(name)).unwrap();
        assert_eq!(data, &extracted, "mismatch for {name}");
    }
}
