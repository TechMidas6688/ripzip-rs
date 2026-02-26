use std::path::PathBuf;

/// All errors that can occur in ripzip operations.
#[derive(Debug, thiserror::Error)]
pub enum RipzipError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("I/O error at {path}: {source}")]
    IoWithPath {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("CRC32 mismatch for {path}: expected {expected:#010x}, got {actual:#010x}")]
    Crc32Mismatch {
        path: String,
        expected: u32,
        actual: u32,
    },

    #[error("path traversal attack detected: {0}")]
    PathTraversal(String),

    #[error("invalid archive: {0}")]
    InvalidArchive(String),

    #[error("unsupported compression method: {0}")]
    UnsupportedCompression(u16),

    #[error("source not found: {0}")]
    SourceNotFound(PathBuf),

    #[error("target directory not found: {0}")]
    TargetDirNotFound(PathBuf),
}

impl RipzipError {
    pub fn io_with_path(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        RipzipError::IoWithPath {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, RipzipError>;
