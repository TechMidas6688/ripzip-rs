//! Benchmark: ripzip (parallel) vs naive single-threaded zip crate
//!
//! Run with: cargo bench -p ripzip

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use ripzip::NoProgress;

// ---------------------------------------------------------------------------
// Naive single-threaded compress using the `zip` crate
// ---------------------------------------------------------------------------
fn naive_compress(source_dir: &Path, output: &Path) {
    let file = fs::File::create(output).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(1));

    for entry in walkdir::WalkDir::new(source_dir).sort_by_file_name() {
        let entry = entry.unwrap();
        let path = entry.path();
        let rel = path.strip_prefix(source_dir).unwrap();

        if rel.as_os_str().is_empty() {
            continue;
        }

        let name = rel.to_string_lossy().replace('\\', "/");

        if entry.file_type().is_dir() {
            zip.add_directory(&name, options).unwrap();
        } else {
            zip.start_file(&name, options).unwrap();
            let data = fs::read(path).unwrap();
            zip.write_all(&data).unwrap();
        }
    }
    zip.finish().unwrap();
}

// ---------------------------------------------------------------------------
// Naive single-threaded extract using the `zip` crate
// ---------------------------------------------------------------------------
fn naive_extract(archive: &Path, output_dir: &Path) {
    let file = fs::File::open(archive).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let out_path = output_dir.join(entry.name());

        if entry.is_dir() {
            fs::create_dir_all(&out_path).unwrap();
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).unwrap();
            fs::write(&out_path, &buf).unwrap();
        }
    }
}

// ---------------------------------------------------------------------------
// Test data generators
// ---------------------------------------------------------------------------

/// Many small text files (simulates a source code tree)
fn create_many_small_files(dir: &Path, count: usize) -> u64 {
    fs::create_dir_all(dir).unwrap();
    let mut total = 0u64;
    for i in 0..count {
        let subdir = dir.join(format!("pkg_{:03}", i / 50));
        fs::create_dir_all(&subdir).unwrap();
        let content = format!(
            "// File {i}\nfn main() {{\n    println!(\"hello from file {i}\");\n}}\n\n{}",
            "// padding\n".repeat(20)
        );
        let bytes = content.len() as u64;
        fs::write(subdir.join(format!("file_{i:04}.rs")), &content).unwrap();
        total += bytes;
    }
    total
}

/// Fewer large compressible files (simulates log files / data)
fn create_large_compressible_files(dir: &Path, count: usize, size_each: usize) -> u64 {
    fs::create_dir_all(dir).unwrap();
    let mut total = 0u64;
    let line = "2024-01-15T10:23:45Z INFO  server::handler > Request processed successfully for user_id=12345 path=/api/v2/data status=200 duration_ms=42\n";
    let data: String = line.repeat(size_each / line.len() + 1);
    let data = &data[..size_each];
    for i in 0..count {
        fs::write(dir.join(format!("log_{i:03}.txt")), data).unwrap();
        total += data.len() as u64;
    }
    total
}

/// Mixed binary + text (simulates a real project with assets)
fn create_mixed_dataset(dir: &Path) -> u64 {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("assets")).unwrap();
    let mut total = 0u64;

    // 200 source files
    for i in 0..200 {
        let content = format!(
            "pub fn func_{i}() -> u64 {{\n    {i}\n}}\n\n{}",
            "// comment line\n".repeat(15)
        );
        fs::write(dir.join("src").join(format!("mod_{i:03}.rs")), &content).unwrap();
        total += content.len() as u64;
    }

    // 10 x 1MB pseudo-binary assets (repeating pattern, moderately compressible)
    let pattern: Vec<u8> = (0..256u16)
        .flat_map(|b| std::iter::repeat_n(b as u8, 16))
        .collect();
    let asset: Vec<u8> = pattern.iter().cycle().take(1_000_000).copied().collect();
    for i in 0..10 {
        fs::write(dir.join("assets").join(format!("image_{i:02}.dat")), &asset).unwrap();
        total += asset.len() as u64;
    }

    total
}

/// 50 x 10MB files — big enough that per-file parallelism dominates
fn create_large_dataset(dir: &Path) -> u64 {
    fs::create_dir_all(dir).unwrap();
    let mut total = 0u64;
    let line = "2024-01-15T10:23:45.123456Z INFO  server::connection_pool > Connection established remote_addr=192.168.1.42:51234 pool_size=24 idle=12 active=12 wait_ms=3\n";
    let data: String = line.repeat(10_000_000 / line.len() + 1);
    let data = &data[..10_000_000];
    for i in 0..50 {
        fs::write(dir.join(format!("data_{i:03}.log")), data).unwrap();
        total += data.len() as u64;
    }
    total
}

/// 100 x 500KB files — medium files, many of them (thread pool stays busy)
fn create_medium_files(dir: &Path) -> u64 {
    fs::create_dir_all(dir).unwrap();
    let mut total = 0u64;
    let line = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.\n";
    let data: String = line.repeat(500_000 / line.len() + 1);
    let data = &data[..500_000];
    for i in 0..100 {
        let subdir = dir.join(format!("group_{:02}", i / 10));
        fs::create_dir_all(&subdir).unwrap();
        fs::write(subdir.join(format!("file_{i:03}.txt")), data).unwrap();
        total += data.len() as u64;
    }
    total
}

// ---------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------

struct BenchResult {
    name: &'static str,
    ripzip_compress_ms: u128,
    naive_compress_ms: u128,
    ripzip_extract_ms: u128,
    naive_extract_ms: u128,
    data_bytes: u64,
    file_count: usize,
    ripzip_archive_bytes: u64,
    naive_archive_bytes: u64,
}

fn run_scenario<F>(name: &'static str, setup: F) -> BenchResult
where
    F: Fn(&Path) -> u64,
{
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let data_bytes = setup(&source);

    let file_count = walkdir::WalkDir::new(&source)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .count();

    // -- Warmup (one run each to prime filesystem caches) --
    let warmup_rip = tmp.path().join("warmup_rip.zip");
    let warmup_naive = tmp.path().join("warmup_naive.zip");
    ripzip::compress_directory(&source, &warmup_rip, 1, &NoProgress).unwrap();
    naive_compress(&source, &warmup_naive);
    let _ = fs::remove_file(&warmup_rip);
    let _ = fs::remove_file(&warmup_naive);

    // -- Compress benchmarks (best of 3) --
    let mut ripzip_compress_best = u128::MAX;
    let mut naive_compress_best = u128::MAX;
    let mut ripzip_archive_bytes = 0u64;
    let mut naive_archive_bytes = 0u64;

    for iteration in 0..3 {
        let rip_out = tmp.path().join(format!("rip_{iteration}.zip"));
        let start = Instant::now();
        ripzip::compress_directory(&source, &rip_out, 1, &NoProgress).unwrap();
        let elapsed = start.elapsed().as_millis();
        ripzip_compress_best = ripzip_compress_best.min(elapsed);
        ripzip_archive_bytes = fs::metadata(&rip_out).unwrap().len();

        let naive_out = tmp.path().join(format!("naive_{iteration}.zip"));
        let start = Instant::now();
        naive_compress(&source, &naive_out);
        let elapsed = start.elapsed().as_millis();
        naive_compress_best = naive_compress_best.min(elapsed);
        naive_archive_bytes = fs::metadata(&naive_out).unwrap().len();
    }

    // -- Extract benchmarks (best of 3, using ripzip's own archive) --
    let archive_for_extract = tmp.path().join("rip_0.zip");
    let mut ripzip_extract_best = u128::MAX;
    let mut naive_extract_best = u128::MAX;

    for iteration in 0..3 {
        let rip_ext = tmp.path().join(format!("rip_ext_{iteration}"));
        let start = Instant::now();
        ripzip::extract_to_directory(&archive_for_extract, &rip_ext, &NoProgress).unwrap();
        let elapsed = start.elapsed().as_millis();
        ripzip_extract_best = ripzip_extract_best.min(elapsed);

        let naive_ext = tmp.path().join(format!("naive_ext_{iteration}"));
        let start = Instant::now();
        naive_extract(&archive_for_extract, &naive_ext);
        let elapsed = start.elapsed().as_millis();
        naive_extract_best = naive_extract_best.min(elapsed);
    }

    BenchResult {
        name,
        ripzip_compress_ms: ripzip_compress_best,
        naive_compress_ms: naive_compress_best,
        ripzip_extract_ms: ripzip_extract_best,
        naive_extract_ms: naive_extract_best,
        data_bytes,
        file_count,
        ripzip_archive_bytes,
        naive_archive_bytes,
    }
}

fn format_bytes(b: u64) -> String {
    if b >= 1_000_000_000 {
        format!("{:.1} GB", b as f64 / 1_000_000_000.0)
    } else if b >= 1_000_000 {
        format!("{:.1} MB", b as f64 / 1_000_000.0)
    } else if b >= 1_000 {
        format!("{:.1} KB", b as f64 / 1_000.0)
    } else {
        format!("{b} B")
    }
}

fn throughput_mbps(bytes: u64, ms: u128) -> String {
    if ms == 0 {
        return "inf".to_string();
    }
    let mbps = (bytes as f64 / 1_000_000.0) / (ms as f64 / 1000.0);
    format!("{mbps:.0} MB/s")
}

fn speedup(baseline_ms: u128, fast_ms: u128) -> String {
    if fast_ms == 0 {
        return "inf".to_string();
    }
    let x = baseline_ms as f64 / fast_ms as f64;
    format!("{x:.1}x")
}

fn main() {
    eprintln!("=== ripzip benchmark: ripzip (parallel) vs zip crate (single-threaded) ===\n");

    let results = vec![
        run_scenario("1000 small files (source tree)", |dir| {
            create_many_small_files(dir, 1000)
        }),
        run_scenario("100 x 500KB files (50MB)", |dir| {
            create_medium_files(dir)
        }),
        run_scenario("20 x 5MB log files (100MB)", |dir| {
            create_large_compressible_files(dir, 20, 5_000_000)
        }),
        run_scenario("50 x 10MB log files (500MB)", |dir| {
            create_large_dataset(dir)
        }),
        run_scenario("Mixed project (200 src + 10MB assets)", |dir| {
            create_mixed_dataset(dir)
        }),
    ];

    // Print results table
    println!("| Scenario | Files | Data | ripzip | zip crate | Speedup | ripzip | zip crate | Speedup |");
    println!("|----------|------:|-----:|-------:|----------:|--------:|-------:|----------:|--------:|");

    for r in &results {
        println!(
            "| {} | {} | {} | {} ({}) | {} ({}) | **{}** | {} ({}) | {} ({}) | **{}** |",
            r.name,
            r.file_count,
            format_bytes(r.data_bytes),
            format!("{}ms", r.ripzip_compress_ms),
            throughput_mbps(r.data_bytes, r.ripzip_compress_ms),
            format!("{}ms", r.naive_compress_ms),
            throughput_mbps(r.data_bytes, r.naive_compress_ms),
            speedup(r.naive_compress_ms, r.ripzip_compress_ms),
            format!("{}ms", r.ripzip_extract_ms),
            throughput_mbps(r.data_bytes, r.ripzip_extract_ms),
            format!("{}ms", r.naive_extract_ms),
            throughput_mbps(r.data_bytes, r.naive_extract_ms),
            speedup(r.naive_extract_ms, r.ripzip_extract_ms),
        );
    }

    println!();

    // Detailed per-scenario output
    for r in &results {
        println!("### {}", r.name);
        println!("  Files: {}  |  Uncompressed: {}", r.file_count, format_bytes(r.data_bytes));
        println!("  ripzip archive: {}  |  zip crate archive: {}", format_bytes(r.ripzip_archive_bytes), format_bytes(r.naive_archive_bytes));
        println!("  Compress:  ripzip {:>6}ms  vs  zip crate {:>6}ms  =>  {}",
            r.ripzip_compress_ms, r.naive_compress_ms,
            speedup(r.naive_compress_ms, r.ripzip_compress_ms));
        println!("  Extract:   ripzip {:>6}ms  vs  zip crate {:>6}ms  =>  {}",
            r.ripzip_extract_ms, r.naive_extract_ms,
            speedup(r.naive_extract_ms, r.ripzip_extract_ms));
        println!();
    }
}
