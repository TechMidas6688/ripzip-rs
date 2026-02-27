//! Benchmark: ripzip (parallel) vs naive single-threaded zip crate
//!
//! Run with: cargo bench -p ripzip
//!
//! Each scenario is sized so the single-threaded baseline takes multiple
//! seconds, giving stable, realistic numbers.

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

/// 50,000 small source files across 500 packages — simulates a large monorepo.
/// Each file ~300 bytes => ~15 MB total. The bottleneck is filesystem metadata,
/// not compression, so this stresses per-file overhead.
fn create_source_tree(dir: &Path) -> u64 {
    fs::create_dir_all(dir).unwrap();
    let mut total = 0u64;
    for i in 0..50_000 {
        let subdir = dir.join(format!("pkg_{:03}", i / 100));
        fs::create_dir_all(&subdir).unwrap();
        let content = format!(
            "// File {i}\nfn main() {{\n    println!(\"hello from file {i}\");\n}}\n\n{}",
            "// padding\n".repeat(20)
        );
        let bytes = content.len() as u64;
        fs::write(subdir.join(format!("file_{i:05}.rs")), &content).unwrap();
        total += bytes;
    }
    total
}

/// 500 x 10 MB log files => 5 GB of highly compressible text.
/// Exercises per-file parallelism at a scale where DEFLATE dominates.
fn create_log_corpus(dir: &Path) -> u64 {
    fs::create_dir_all(dir).unwrap();
    let mut total = 0u64;
    let line = "2024-01-15T10:23:45.123Z INFO  server::handler > Request processed user_id=12345 path=/api/v2/data status=200 duration_ms=42 bytes_sent=8192 request_id=abc-def-123\n";
    let data: String = line.repeat(10_000_000 / line.len() + 1);
    let data = &data[..10_000_000];
    for i in 0..500 {
        let subdir = dir.join(format!("shard_{:02}", i / 50));
        fs::create_dir_all(&subdir).unwrap();
        fs::write(subdir.join(format!("log_{i:03}.txt")), data).unwrap();
        total += data.len() as u64;
    }
    total
}

/// 100 x 50 MB moderately compressible binary blobs (repeating pattern, ~4:1 ratio).
/// Simulates compiled assets, serialized data, etc.
fn create_binary_corpus(dir: &Path) -> u64 {
    fs::create_dir_all(dir).unwrap();
    let mut total = 0u64;
    // Repeating 4KB pattern — compressible but not trivially so
    let pattern: Vec<u8> = (0..4096u32).map(|i| ((i * 7 + 13) % 256) as u8).collect();
    let blob: Vec<u8> = pattern.iter().cycle().take(50_000_000).copied().collect();
    for i in 0..100 {
        fs::write(dir.join(format!("blob_{i:03}.dat")), &blob).unwrap();
        total += blob.len() as u64;
    }
    total
}

/// Realistic mixed project: 10,000 source files + 50 x 20 MB assets => ~1 GB + a few MB of source.
/// Simulates a game project or webapp with many code files and large media.
fn create_mixed_project(dir: &Path) -> u64 {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("assets")).unwrap();
    let mut total = 0u64;

    // 10,000 source files (~500 bytes each => ~5 MB)
    for i in 0..10_000 {
        let subdir = dir.join("src").join(format!("module_{:03}", i / 100));
        fs::create_dir_all(&subdir).unwrap();
        let content = format!(
            "pub struct Type{i} {{\n    field: u64,\n}}\n\nimpl Type{i} {{\n    pub fn new() -> Self {{\n        Self {{ field: {i} }}\n    }}\n}}\n\n{}",
            "// filler comment line for realistic file size\n".repeat(5)
        );
        fs::write(subdir.join(format!("type_{i:05}.rs")), &content).unwrap();
        total += content.len() as u64;
    }

    // 50 x 20 MB assets (repeating pattern, moderately compressible)
    let pattern: Vec<u8> = (0..256u16)
        .flat_map(|b| std::iter::repeat_n(b as u8, 64))
        .collect();
    let asset: Vec<u8> = pattern.iter().cycle().take(20_000_000).copied().collect();
    for i in 0..50 {
        fs::write(
            dir.join("assets").join(format!("texture_{i:02}.dat")),
            &asset,
        )
        .unwrap();
        total += asset.len() as u64;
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
    ripzip_zstd_compress_ms: u128,
    ripzip_zstd_extract_ms: u128,
    data_bytes: u64,
    file_count: usize,
    ripzip_archive_bytes: u64,
    naive_archive_bytes: u64,
    ripzip_zstd_archive_bytes: u64,
}

fn run_scenario<F>(name: &'static str, setup: F) -> BenchResult
where
    F: Fn(&Path) -> u64,
{
    eprint!("  Setting up {name}...");
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let data_bytes = setup(&source);

    let file_count = walkdir::WalkDir::new(&source)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .count();

    eprintln!(
        " {} files, {:.0} MB",
        file_count,
        data_bytes as f64 / 1_000_000.0
    );

    // -- Warmup (one run each to prime filesystem caches) --
    eprint!("    Warmup...");
    let warmup_rip = tmp.path().join("warmup_rip.zip");
    let warmup_naive = tmp.path().join("warmup_naive.zip");
    ripzip::compress_directory(
        &source,
        &warmup_rip,
        1,
        ripzip::CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();
    naive_compress(&source, &warmup_naive);
    let _ = fs::remove_file(&warmup_rip);
    let _ = fs::remove_file(&warmup_naive);
    eprintln!(" done");

    // -- Compress benchmarks (best of 5) --
    eprint!("    Compress (5 iterations)...");
    let mut ripzip_compress_best = u128::MAX;
    let mut naive_compress_best = u128::MAX;
    let mut ripzip_archive_bytes = 0u64;
    let mut naive_archive_bytes = 0u64;

    for iteration in 0..5 {
        let rip_out = tmp.path().join(format!("rip_{iteration}.zip"));
        let start = Instant::now();
        ripzip::compress_directory(
            &source,
            &rip_out,
            1,
            ripzip::CompressionMethod::default(),
            &NoProgress,
        )
        .unwrap();
        let elapsed = start.elapsed().as_millis();
        ripzip_compress_best = ripzip_compress_best.min(elapsed);
        ripzip_archive_bytes = fs::metadata(&rip_out).unwrap().len();
        if iteration > 0 {
            fs::remove_file(&rip_out).ok();
        }

        let naive_out = tmp.path().join(format!("naive_{iteration}.zip"));
        let start = Instant::now();
        naive_compress(&source, &naive_out);
        let elapsed = start.elapsed().as_millis();
        naive_compress_best = naive_compress_best.min(elapsed);
        naive_archive_bytes = fs::metadata(&naive_out).unwrap().len();
        fs::remove_file(&naive_out).ok();
    }
    eprintln!(" done");

    // -- Extract benchmarks (best of 5, using ripzip's own Deflate archive) --
    eprint!("    Extract Deflate (5 iterations)...");
    let archive_for_extract = tmp.path().join("rip_0.zip");
    let mut ripzip_extract_best = u128::MAX;
    let mut naive_extract_best = u128::MAX;

    for iteration in 0..5 {
        let rip_ext = tmp.path().join(format!("rip_ext_{iteration}"));
        let start = Instant::now();
        ripzip::extract_to_directory(&archive_for_extract, &rip_ext, &NoProgress).unwrap();
        let elapsed = start.elapsed().as_millis();
        ripzip_extract_best = ripzip_extract_best.min(elapsed);
        // Clean up to avoid filling disk
        fs::remove_dir_all(&rip_ext).ok();

        let naive_ext = tmp.path().join(format!("naive_ext_{iteration}"));
        let start = Instant::now();
        naive_extract(&archive_for_extract, &naive_ext);
        let elapsed = start.elapsed().as_millis();
        naive_extract_best = naive_extract_best.min(elapsed);
        fs::remove_dir_all(&naive_ext).ok();
    }
    eprintln!(" done");

    // -- Zstd compress benchmarks (best of 5) --
    eprint!("    Compress Zstd (5 iterations)...");
    let mut ripzip_zstd_compress_best = u128::MAX;
    let mut ripzip_zstd_archive_bytes = 0u64;

    // Warmup
    let warmup_zstd = tmp.path().join("warmup_zstd.zip");
    ripzip::compress_directory(
        &source,
        &warmup_zstd,
        1,
        ripzip::CompressionMethod::Zstd,
        &NoProgress,
    )
    .unwrap();
    let _ = fs::remove_file(&warmup_zstd);

    for iteration in 0..5 {
        let zstd_out = tmp.path().join(format!("zstd_{iteration}.zip"));
        let start = Instant::now();
        ripzip::compress_directory(
            &source,
            &zstd_out,
            1,
            ripzip::CompressionMethod::Zstd,
            &NoProgress,
        )
        .unwrap();
        let elapsed = start.elapsed().as_millis();
        ripzip_zstd_compress_best = ripzip_zstd_compress_best.min(elapsed);
        ripzip_zstd_archive_bytes = fs::metadata(&zstd_out).unwrap().len();
        if iteration > 0 {
            fs::remove_file(&zstd_out).ok();
        }
    }
    eprintln!(" done");

    // -- Zstd extract benchmarks (best of 5) --
    eprint!("    Extract Zstd (5 iterations)...");
    let zstd_archive_for_extract = tmp.path().join("zstd_0.zip");
    let mut ripzip_zstd_extract_best = u128::MAX;

    for iteration in 0..5 {
        let zstd_ext = tmp.path().join(format!("zstd_ext_{iteration}"));
        let start = Instant::now();
        ripzip::extract_to_directory(&zstd_archive_for_extract, &zstd_ext, &NoProgress).unwrap();
        let elapsed = start.elapsed().as_millis();
        ripzip_zstd_extract_best = ripzip_zstd_extract_best.min(elapsed);
        fs::remove_dir_all(&zstd_ext).ok();
    }
    eprintln!(" done");

    BenchResult {
        name,
        ripzip_compress_ms: ripzip_compress_best,
        naive_compress_ms: naive_compress_best,
        ripzip_extract_ms: ripzip_extract_best,
        naive_extract_ms: naive_extract_best,
        ripzip_zstd_compress_ms: ripzip_zstd_compress_best,
        ripzip_zstd_extract_ms: ripzip_zstd_extract_best,
        data_bytes,
        file_count,
        ripzip_archive_bytes,
        naive_archive_bytes,
        ripzip_zstd_archive_bytes,
    }
}

fn format_bytes(b: u64) -> String {
    if b >= 1_000_000_000 {
        format!("{:.1} GB", b as f64 / 1_000_000_000.0)
    } else if b >= 1_000_000 {
        format!("{:.0} MB", b as f64 / 1_000_000.0)
    } else if b >= 1_000 {
        format!("{:.0} KB", b as f64 / 1_000.0)
    } else {
        format!("{b} B")
    }
}

fn format_time(ms: u128) -> String {
    if ms >= 1000 {
        format!("{:.2}s", ms as f64 / 1000.0)
    } else {
        format!("{ms}ms")
    }
}

fn throughput(bytes: u64, ms: u128) -> String {
    if ms == 0 {
        return "---".to_string();
    }
    let mbps = (bytes as f64 / 1_000_000.0) / (ms as f64 / 1000.0);
    if mbps >= 1000.0 {
        format!("{:.1} GB/s", mbps / 1000.0)
    } else {
        format!("{mbps:.0} MB/s")
    }
}

fn speedup(baseline_ms: u128, fast_ms: u128) -> String {
    if fast_ms == 0 {
        return "---".to_string();
    }
    let x = baseline_ms as f64 / fast_ms as f64;
    format!("{x:.1}x")
}

fn main() {
    eprintln!("=== ripzip benchmark: parallel vs single-threaded (best of 5) ===\n");

    let results = vec![
        run_scenario("50k small files (source tree)", |dir| {
            create_source_tree(dir)
        }),
        run_scenario("500 x 10MB log files (5GB)", |dir| create_log_corpus(dir)),
        run_scenario("100 x 50MB binary blobs (5GB)", |dir| {
            create_binary_corpus(dir)
        }),
        run_scenario("Mixed project (10k src + 1GB assets)", |dir| {
            create_mixed_project(dir)
        }),
    ];

    // Markdown tables for README
    println!();
    println!("### Compression");
    println!();
    println!("| Scenario | Files | Data | ripzip | zip crate | Speedup |");
    println!("|----------|------:|-----:|-------:|----------:|--------:|");
    for r in &results {
        println!(
            "| {} | {} | {} | {} ({}) | {} ({}) | **{}** |",
            r.name,
            r.file_count,
            format_bytes(r.data_bytes),
            format_time(r.ripzip_compress_ms),
            throughput(r.data_bytes, r.ripzip_compress_ms),
            format_time(r.naive_compress_ms),
            throughput(r.data_bytes, r.naive_compress_ms),
            speedup(r.naive_compress_ms, r.ripzip_compress_ms),
        );
    }

    println!();
    println!("### Extraction");
    println!();
    println!("| Scenario | Files | Data | ripzip | zip crate | Speedup |");
    println!("|----------|------:|-----:|-------:|----------:|--------:|");
    for r in &results {
        println!(
            "| {} | {} | {} | {} ({}) | {} ({}) | **{}** |",
            r.name,
            r.file_count,
            format_bytes(r.data_bytes),
            format_time(r.ripzip_extract_ms),
            throughput(r.data_bytes, r.ripzip_extract_ms),
            format_time(r.naive_extract_ms),
            throughput(r.data_bytes, r.naive_extract_ms),
            speedup(r.naive_extract_ms, r.ripzip_extract_ms),
        );
    }

    // Zstd vs Deflate comparison
    println!();
    println!("### Zstd vs Deflate (ripzip, both parallel)");
    println!();
    println!(
        "| Scenario | Files | Data | Deflate | Zstd | Zstd speedup | Deflate archive | Zstd archive |"
    );
    println!(
        "|----------|------:|-----:|--------:|-----:|-------------:|----------------:|-------------:|"
    );
    for r in &results {
        println!(
            "| {} | {} | {} | {} ({}) | {} ({}) | **{}** | {} | {} |",
            r.name,
            r.file_count,
            format_bytes(r.data_bytes),
            format_time(r.ripzip_compress_ms),
            throughput(r.data_bytes, r.ripzip_compress_ms),
            format_time(r.ripzip_zstd_compress_ms),
            throughput(r.data_bytes, r.ripzip_zstd_compress_ms),
            speedup(r.ripzip_compress_ms, r.ripzip_zstd_compress_ms),
            format_bytes(r.ripzip_archive_bytes),
            format_bytes(r.ripzip_zstd_archive_bytes),
        );
    }

    println!();
    println!("### Zstd vs Deflate extraction (ripzip, both parallel)");
    println!();
    println!("| Scenario | Files | Data | Deflate extract | Zstd extract | Zstd speedup |");
    println!("|----------|------:|-----:|----------------:|-------------:|-------------:|");
    for r in &results {
        println!(
            "| {} | {} | {} | {} ({}) | {} ({}) | **{}** |",
            r.name,
            r.file_count,
            format_bytes(r.data_bytes),
            format_time(r.ripzip_extract_ms),
            throughput(r.data_bytes, r.ripzip_extract_ms),
            format_time(r.ripzip_zstd_extract_ms),
            throughput(r.data_bytes, r.ripzip_zstd_extract_ms),
            speedup(r.ripzip_extract_ms, r.ripzip_zstd_extract_ms),
        );
    }

    println!();
    println!("---");
    println!();

    // Detailed per-scenario
    for r in &results {
        println!("**{}**", r.name);
        println!(
            "  {} files | {} uncompressed | Deflate archive {} | Zstd archive {} | zip crate archive {}",
            r.file_count,
            format_bytes(r.data_bytes),
            format_bytes(r.ripzip_archive_bytes),
            format_bytes(r.ripzip_zstd_archive_bytes),
            format_bytes(r.naive_archive_bytes),
        );
        println!(
            "  Compress:  Deflate {}  |  Zstd {}  |  zip crate {}",
            format_time(r.ripzip_compress_ms),
            format_time(r.ripzip_zstd_compress_ms),
            format_time(r.naive_compress_ms),
        );
        println!(
            "  Extract:   Deflate {}  |  Zstd {}  |  zip crate {}",
            format_time(r.ripzip_extract_ms),
            format_time(r.ripzip_zstd_extract_ms),
            format_time(r.naive_extract_ms),
        );
        println!();
    }
}
