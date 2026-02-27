mod progress_bar;

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use progress_bar::IndicatifReporter;
use ripzip::{CompressionMethod, NoProgress};

#[derive(Parser)]
#[command(name = "ripzip", about = "A multi-threaded zip/unzip tool", version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Compress a directory into a ZIP archive
    #[command(alias = "c")]
    Compress {
        /// Directory to compress
        dir: PathBuf,

        /// Output ZIP file path
        #[arg(short, long)]
        output: PathBuf,

        /// Compression level (1 = fastest, 9 = best)
        #[arg(short, long, default_value = "1")]
        level: u32,

        /// Compression method: "deflate" or "zstd"
        #[arg(short, long, default_value = "deflate")]
        method: String,

        /// Suppress progress output
        #[arg(short, long)]
        quiet: bool,
    },

    /// Extract a ZIP archive to a directory
    #[command(alias = "x")]
    Extract {
        /// ZIP archive to extract
        archive: PathBuf,

        /// Output directory (defaults to current directory)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Suppress progress output
        #[arg(short, long)]
        quiet: bool,
    },

    /// List contents of a ZIP archive
    #[command(alias = "l")]
    List {
        /// ZIP archive to list
        archive: PathBuf,

        /// Show detailed information
        #[arg(short, long)]
        verbose: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Compress {
            dir,
            output,
            level,
            method,
            quiet,
        } => {
            let compression_method = match method.to_lowercase().as_str() {
                "deflate" => CompressionMethod::Deflate,
                "zstd" => CompressionMethod::Zstd,
                other => anyhow::bail!(
                    "unknown compression method: {other} (expected \"deflate\" or \"zstd\")"
                ),
            };
            if quiet {
                ripzip::compress_directory(&dir, &output, level, compression_method, &NoProgress)
                    .context("compression failed")?;
            } else {
                let reporter = IndicatifReporter::new();
                ripzip::compress_directory(&dir, &output, level, compression_method, &reporter)
                    .context("compression failed")?;
            }
            println!("Created {}", output.display());
        }

        Commands::Extract {
            archive,
            output,
            quiet,
        } => {
            let output_dir = output.unwrap_or_else(|| PathBuf::from("."));
            if quiet {
                ripzip::extract_to_directory(&archive, &output_dir, &NoProgress)
                    .context("extraction failed")?;
            } else {
                let reporter = IndicatifReporter::new();
                ripzip::extract_to_directory(&archive, &output_dir, &reporter)
                    .context("extraction failed")?;
            }
            println!("Extracted to {}", output_dir.display());
        }

        Commands::List { archive, verbose } => {
            let entries = ripzip::list_archive(&archive).context("failed to read archive")?;

            if verbose {
                println!(
                    "{:<12} {:<12} {:<8} {}",
                    "Compressed", "Original", "Method", "Name"
                );
                println!("{}", "-".repeat(60));
                for entry in &entries {
                    let method = match entry.compression_method {
                        0 => "Stored",
                        8 => "Deflate",
                        93 => "Zstd",
                        m => &format!("#{m}").leak(),
                    };
                    println!(
                        "{:<12} {:<12} {:<8} {}",
                        entry.compressed_size, entry.uncompressed_size, method, entry.file_name
                    );
                }
            } else {
                for entry in &entries {
                    println!("{}", entry.file_name);
                }
            }

            let total_files = entries.iter().filter(|e| !e.is_dir).count();
            let total_size: u64 = entries.iter().map(|e| e.uncompressed_size).sum();
            println!("\n{total_files} files, {total_size} bytes uncompressed");
        }
    }

    Ok(())
}
