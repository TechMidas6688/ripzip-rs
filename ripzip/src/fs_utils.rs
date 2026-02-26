use std::path::{Component, Path, PathBuf};

use crate::error::{Result, RipzipError};

/// Convert a path to a Windows extended-length path (`\\?\`) if needed.
/// This allows paths longer than MAX_PATH (260 chars) on Windows.
/// On non-Windows platforms, returns the path unchanged.
pub fn to_long_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        // Already has the prefix
        let s = path.to_string_lossy();
        if s.starts_with(r"\\?\") {
            return path.to_path_buf();
        }

        // Only apply to absolute paths — canonicalize to get absolute
        if let Ok(canonical) = std::fs::canonicalize(path) {
            let s = canonical.to_string_lossy();
            if !s.starts_with(r"\\?\") {
                return PathBuf::from(format!(r"\\?\{s}"));
            }
            return canonical;
        }

        // If canonicalize fails (e.g., path doesn't exist yet),
        // try to build the long path from the parent
        if let Some(parent) = path.parent() {
            if let Some(file_name) = path.file_name() {
                if let Ok(canonical_parent) = std::fs::canonicalize(parent) {
                    let long_parent = if canonical_parent.to_string_lossy().starts_with(r"\\?\") {
                        canonical_parent
                    } else {
                        PathBuf::from(format!(r"\\?\{}", canonical_parent.to_string_lossy()))
                    };
                    return long_parent.join(file_name);
                }
            }
        }

        path.to_path_buf()
    }

    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// Validate that a path from a ZIP archive is safe to extract.
/// Rejects path traversal attacks (zip-slip), absolute paths, and Windows drive letters.
pub fn validate_extract_path(path: &str) -> Result<()> {
    // Reject empty paths
    if path.is_empty() {
        return Err(RipzipError::PathTraversal(
            "empty path".to_string(),
        ));
    }

    // Reject absolute paths (Unix and Windows)
    if path.starts_with('/') || path.starts_with('\\') {
        return Err(RipzipError::PathTraversal(format!(
            "absolute path: {path}"
        )));
    }

    // Reject Windows drive letters (C:, D:, etc.)
    if path.len() >= 2 && path.as_bytes()[1] == b':' && path.as_bytes()[0].is_ascii_alphabetic() {
        return Err(RipzipError::PathTraversal(format!(
            "Windows drive letter: {path}"
        )));
    }

    // Reject paths containing ..
    let normalized = path.replace('\\', "/");
    for component in Path::new(&normalized).components() {
        match component {
            Component::ParentDir => {
                return Err(RipzipError::PathTraversal(format!(
                    "parent directory traversal: {path}"
                )));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(RipzipError::PathTraversal(format!(
                    "absolute path component: {path}"
                )));
            }
            _ => {}
        }
    }

    Ok(())
}

/// Convert a filesystem path to a ZIP-compatible relative path (forward slashes).
pub fn path_to_zip_name(path: &Path, is_dir: bool) -> String {
    let mut name = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");

    if is_dir && !name.ends_with('/') {
        name.push('/');
    }

    name
}

/// Information about a file found during directory walking.
pub struct FileEntry {
    /// Absolute path on disk.
    pub disk_path: std::path::PathBuf,
    /// Relative path for the ZIP archive (forward slashes).
    pub archive_name: String,
    /// File size in bytes.
    pub size: u64,
    /// Whether this is a directory entry.
    pub is_dir: bool,
    /// Last modification time.
    pub modified: std::time::SystemTime,
}

/// Walk a directory and collect all file entries.
/// Uses Windows long path support for paths exceeding MAX_PATH.
pub fn walk_directory(root: &Path) -> Result<Vec<FileEntry>> {
    let root_long = to_long_path(root);
    let root = if root_long.exists() { &root_long } else { root };
    if !root.exists() {
        return Err(RipzipError::SourceNotFound(root.to_path_buf()));
    }

    let mut entries = Vec::new();

    for result in walkdir::WalkDir::new(root)
        .follow_links(true)
        .sort_by_file_name()
    {
        let dir_entry = result.map_err(|e| {
            RipzipError::IoWithPath {
                path: e.path().unwrap_or(root).to_path_buf(),
                source: std::io::Error::new(std::io::ErrorKind::Other, e.to_string()),
            }
        })?;

        let path = dir_entry.path();
        let relative = path.strip_prefix(root).map_err(|e| {
            RipzipError::IoWithPath {
                path: path.to_path_buf(),
                source: std::io::Error::new(std::io::ErrorKind::Other, e.to_string()),
            }
        })?;

        // Skip the root directory itself
        if relative.as_os_str().is_empty() {
            continue;
        }

        let metadata = dir_entry.metadata().map_err(|e| {
            RipzipError::IoWithPath {
                path: path.to_path_buf(),
                source: std::io::Error::new(std::io::ErrorKind::Other, e.to_string()),
            }
        })?;

        let is_dir = metadata.is_dir();
        let size = if is_dir { 0 } else { metadata.len() };
        let modified = metadata.modified().unwrap_or(std::time::UNIX_EPOCH);

        entries.push(FileEntry {
            disk_path: path.to_path_buf(),
            archive_name: path_to_zip_name(relative, is_dir),
            size,
            is_dir,
            modified,
        });
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_safe_paths() {
        assert!(validate_extract_path("file.txt").is_ok());
        assert!(validate_extract_path("dir/file.txt").is_ok());
        assert!(validate_extract_path("a/b/c/d.txt").is_ok());
        assert!(validate_extract_path("dir/").is_ok());
    }

    #[test]
    fn test_reject_parent_traversal() {
        assert!(validate_extract_path("../etc/passwd").is_err());
        assert!(validate_extract_path("foo/../../etc/passwd").is_err());
        assert!(validate_extract_path("..").is_err());
    }

    #[test]
    fn test_reject_absolute_paths() {
        assert!(validate_extract_path("/etc/passwd").is_err());
        assert!(validate_extract_path("\\Windows\\System32").is_err());
    }

    #[test]
    fn test_reject_windows_drive_letters() {
        assert!(validate_extract_path("C:\\Windows\\System32").is_err());
        assert!(validate_extract_path("D:file.txt").is_err());
    }

    #[test]
    fn test_reject_empty_path() {
        assert!(validate_extract_path("").is_err());
    }

    #[test]
    fn test_path_to_zip_name() {
        let p = Path::new("dir").join("file.txt");
        assert_eq!(path_to_zip_name(&p, false), "dir/file.txt");

        let p = Path::new("dir").join("subdir");
        assert_eq!(path_to_zip_name(&p, true), "dir/subdir/");
    }
}
