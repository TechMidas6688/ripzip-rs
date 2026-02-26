# ripzip

The fastest zip/unzip library and CLI for Rust. Parallel compression and extraction with industrial-grade safety guarantees.

## Features

- **Parallel compression** -- files are compressed concurrently with rayon + flate2 (zlib-rs), then assembled into a valid ZIP archive
- **Parallel extraction** -- files are decompressed concurrently from mmap'd archives with zero-copy reads
- **CRC32 on every file** -- SIMD-accelerated (crc32fast), validated on every extraction
- **Atomic writes** -- tempfile + rename; a crash mid-operation leaves no partial files
- **Path traversal prevention** -- rejects `../` attacks, absolute paths, and Windows drive letters before any extraction begins
- **ZIP64 support** -- automatic for >65,535 entries, >4 GB files, or >4 GB offsets
- **Incompressible data detection** -- falls back to Stored when DEFLATE would inflate the data
- **Windows long path support** -- `\\?\` extended-length paths for paths exceeding MAX_PATH (260 chars)
- **Memory bounded** -- files under 64 MB compress in memory; larger files stream through temp files
- **Deterministic output** -- archives are byte-identical across runs (entries sorted by path)

## Benchmarks

**ripzip** (parallel, rayon + flate2/zlib-rs) vs the **zip crate** (single-threaded, miniz_oxide). Both at DEFLATE compression level 1. Best of 3 runs, filesystem caches warm.

*CPU: Intel Core i7-14700K (28 logical cores) -- Windows 11*

### Compression

| Scenario | Files | Data | ripzip | zip crate | Speedup |
|----------|------:|-----:|-------:|----------:|--------:|
| 1,000 small source files | 1,000 | 284 KB | 28 ms | 46 ms | **1.6x** |
| 100 x 500 KB text files | 100 | 50 MB | 6 ms | 15 ms | **2.5x** |
| 20 x 5 MB log files | 20 | 100 MB | 12 ms | 44 ms | **3.7x** |
| 50 x 10 MB log files | 50 | 500 MB | 40 ms | 223 ms | **5.6x** |
| Mixed (200 src + 10 MB assets) | 210 | 10 MB | 5 ms | 21 ms | **4.2x** |

### Extraction

| Scenario | Files | Data | ripzip | zip crate | Speedup |
|----------|------:|-----:|-------:|----------:|--------:|
| 1,000 small source files | 1,000 | 284 KB | 291 ms | 258 ms | 0.9x |
| 100 x 500 KB text files | 100 | 50 MB | 31 ms | 72 ms | **2.3x** |
| 20 x 5 MB log files | 20 | 100 MB | 18 ms | 93 ms | **5.2x** |
| 50 x 10 MB log files | 50 | 500 MB | 84 ms | 364 ms | **4.3x** |
| Mixed (200 src + 10 MB assets) | 210 | 10 MB | 134 ms | 65 ms | 0.5x |

**Takeaway:** ripzip compresses 1.6--5.6x faster across all workloads. For extraction, it's 2--5x faster on medium-to-large files where parallel decompression dominates. On workloads with thousands of tiny files, per-file atomic write overhead (tempfile + rename for crash safety) makes it roughly even with the zip crate's direct writes.

Archive sizes are identical between the two -- same DEFLATE algorithm, same compression level.

### Run benchmarks yourself

```
cargo bench -p ripzip
```

## Library Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
ripzip = { path = "ripzip" }
```

```rust
use std::path::Path;
use ripzip::{NoProgress, compress_directory, extract_to_directory};

// Compress a directory
compress_directory(
    Path::new("my_project/"),
    Path::new("my_project.zip"),
    1,           // compression level (1=fastest, 9=smallest)
    &NoProgress, // or implement ProgressReporter for progress bars
)?;

// Extract an archive
extract_to_directory(
    Path::new("my_project.zip"),
    Path::new("output/"),
    &NoProgress,
)?;
```

### Progress Reporting

Implement the `ProgressReporter` trait for real-time progress updates:

```rust
use ripzip::ProgressReporter;

struct MyReporter;

impl ProgressReporter for MyReporter {
    fn start(&self, total_files: u64, total_bytes: u64) {
        println!("Processing {total_files} files ({total_bytes} bytes)");
    }

    fn progress(&self, bytes_delta: u64) {
        // Called from worker threads -- use atomics for aggregation.
        // bytes_delta is uncompressed bytes just processed.
    }

    fn finish(&self) {
        println!("Done!");
    }
}
```

Progress callbacks fire at chunk granularity (256 KB), so even single large files show smooth progress.

## CLI

```
cargo install --path ripzip-cli
```

```
ripzip compress <DIR> -o <FILE> [--level 1-9] [--quiet]
ripzip extract <ARCHIVE> [-o <DIR>] [--quiet]
ripzip list <ARCHIVE> [--verbose]
```

Aliases: `c`, `x`, `l`.

```
$ ripzip compress my_project/ -o my_project.zip
 [00:00:00] [####################################] 142.3MB/142.3MB (1.8GB/s)
Created my_project.zip

$ ripzip extract my_project.zip -o output/
 [00:00:00] [####################################] 142.3MB/142.3MB (3.2GB/s)
Extracted to output/

$ ripzip list my_project.zip --verbose
Compressed   Original     Method   Name
------------------------------------------------------------
1234         5678         Deflate  src/main.rs
0            0            Stored   assets/

210 files, 142300000 bytes uncompressed
```

## Safety Guarantees

1. **CRC32 on every file** -- computed during compression, validated during extraction. Tampered or corrupt archives are rejected.
2. **Atomic writes** -- every output file is written to a tempfile first, then renamed into place. A crash or power loss mid-operation never leaves partial files.
3. **Path traversal prevention** -- all archive paths are validated before any extraction. Paths containing `..`, absolute paths, and Windows drive letters are rejected.
4. **ZIP64** -- automatically used when entry counts exceed 65,535, file sizes exceed 4 GB, or offsets exceed 4 GB.
5. **fsync before rename** -- data is flushed to disk before the atomic rename, ensuring durability.
6. **Incompressible data detection** -- if DEFLATE produces output larger than the input, the file is stored uncompressed.

## Architecture

```
                     COMPRESSION PIPELINE

  walkdir ──> Vec<FileEntry> ──> rayon::par_iter ──> Vec<CompressedEntry>
                                      |
                              per-file: read + CRC32 + DEFLATE
                              (< 64MB in memory, >= 64MB via temp file)
                                      |
                                      v
                            sequential ZIP assembly
                        (local headers + data + central dir + EOCD)
                                      |
                                  fsync + rename


                     EXTRACTION PIPELINE

  open archive ──> mmap (< 2GB) or per-thread file handles (>= 2GB)
       |
  parse EOCD ──> parse central directory ──> validate all paths
       |
  create directories (sequential)
       |
  rayon::par_iter (per file):
       zero-copy slice from mmap ──> DEFLATE + CRC32 ──> tempfile + rename
```

## Project Structure

```
ripzip-rs/
  ripzip/           # Library crate
    src/
      lib.rs              # Public API
      error.rs            # RipzipError enum
      progress.rs         # ProgressReporter trait
      fs_utils.rs         # Path validation, directory walking, long path support
      compress/           # Compression pipeline
        mod.rs            # Orchestrator
        parallel.rs       # Per-file compression
        zip_writer.rs     # ZIP format assembler
      extract/            # Extraction pipeline
        mod.rs            # Orchestrator
        parallel.rs       # Per-file extraction + CRC validation
        zip_reader.rs     # EOCD + central directory parser
      zip_format/         # ZIP binary format
        mod.rs            # Constants, helpers
        local_header.rs   # Local file header
        central_dir.rs    # Central directory entry
        eocd.rs           # End of Central Directory
        zip64.rs          # ZIP64 extensions
        crc.rs            # CRC32 helpers
    tests/
      integration/        # 73 integration tests across 13 categories
    benches/
      compare.rs          # ripzip vs zip crate benchmarks
  ripzip-cli/       # CLI binary (clap + indicatif)
```

## Testing

98 tests: 25 unit tests + 73 integration tests.

```
cargo test
```

Integration test categories: round-trip, empty files, unicode filenames, large files, deep directories, progress callbacks, error handling, CRC validation, path traversal, parallel determinism, binary data, single files, interop with the `zip` crate, Windows long paths.

## License

MIT
