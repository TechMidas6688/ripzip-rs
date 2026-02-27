use std::fs;
use std::path::Path;
use std::time::SystemTime;

use ripzip::compress::parallel::{compress_entry, CompressedData};
use ripzip::fs_utils::FileEntry;
use ripzip::{compress_directory, CompressionMethod, NoProgress};

/// Verify that large-file temp files are created in the specified temp_dir,
/// not in the system temp directory.
#[test]
fn test_large_file_temp_created_in_output_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let output_dir = tmp.path().join("output");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();

    // Create a small but non-empty source file
    let file_path = source_dir.join("data.txt");
    fs::write(&file_path, "hello world").unwrap();

    let entry = FileEntry {
        disk_path: file_path,
        archive_name: "data.txt".to_string(),
        size: 11,
        is_dir: false,
        modified: SystemTime::now(),
    };

    // in_memory_threshold = 1 forces any file with size >= 1 through the large-file path
    let result = compress_entry(
        &entry,
        6,
        CompressionMethod::Deflate,
        &NoProgress,
        1,
        &output_dir,
    )
    .expect("compress_entry should succeed");

    match &result.data {
        CompressedData::OnDisk(temp_path) => {
            let parent = temp_path.parent().expect("temp path should have a parent");
            assert_eq!(
                parent, output_dir,
                "temp file should be in output_dir ({output_dir:?}), but was in {parent:?}"
            );
        }
        CompressedData::InMemory(_) | CompressedData::Empty => {
            panic!(
                "expected OnDisk variant for large-file path, got {:?}",
                match &result.data {
                    CompressedData::InMemory(_) => "InMemory",
                    CompressedData::Empty => "Empty",
                    _ => unreachable!(),
                }
            );
        }
    }
}

/// Same check but with Zstd compression method.
#[test]
fn test_large_file_temp_created_in_output_dir_zstd() {
    let tmp = tempfile::tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let output_dir = tmp.path().join("output");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();

    let file_path = source_dir.join("data.txt");
    fs::write(&file_path, "hello world").unwrap();

    let entry = FileEntry {
        disk_path: file_path,
        archive_name: "data.txt".to_string(),
        size: 11,
        is_dir: false,
        modified: SystemTime::now(),
    };

    let result = compress_entry(
        &entry,
        3,
        CompressionMethod::Zstd,
        &NoProgress,
        1,
        &output_dir,
    )
    .expect("compress_entry should succeed");

    match &result.data {
        CompressedData::OnDisk(temp_path) => {
            let parent = temp_path.parent().expect("temp path should have a parent");
            assert_eq!(
                parent, output_dir,
                "temp file should be in output_dir ({output_dir:?}), but was in {parent:?}"
            );
        }
        CompressedData::InMemory(_) | CompressedData::Empty => {
            panic!("expected OnDisk variant for large-file path");
        }
    }
}

/// When compression doesn't help (stored fallback), the temp file should still
/// be in the specified temp_dir.
#[test]
fn test_stored_fallback_temp_created_in_output_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let output_dir = tmp.path().join("output");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();

    // Incompressible data — random-ish bytes that won't compress smaller
    let data: Vec<u8> = (0..4096).map(|i| (i * 251 + 97) as u8).collect();
    let file_path = source_dir.join("random.bin");
    fs::write(&file_path, &data).unwrap();

    let entry = FileEntry {
        disk_path: file_path,
        archive_name: "random.bin".to_string(),
        size: data.len() as u64,
        is_dir: false,
        modified: SystemTime::now(),
    };

    let result = compress_entry(
        &entry,
        6,
        CompressionMethod::Deflate,
        &NoProgress,
        1,
        &output_dir,
    )
    .expect("compress_entry should succeed");

    match &result.data {
        CompressedData::OnDisk(temp_path) => {
            let parent = temp_path.parent().expect("temp path should have a parent");
            assert_eq!(
                parent, output_dir,
                "stored-fallback temp file should be in output_dir ({output_dir:?}), but was in {parent:?}"
            );
        }
        CompressedData::InMemory(_) | CompressedData::Empty => {
            panic!("expected OnDisk variant for large-file stored-fallback path");
        }
    }
}

/// Helper: get the unique file identity (inode on Unix, file index on Windows).
/// A rename preserves the source file's identity; the target path gets a new
/// identity (the one the temp file had). So if a pre-existing file at the
/// output path has identity X, and after compression the output has identity Y,
/// then Y != X proves the file was replaced via rename, not overwritten in place.
fn file_identity(path: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(path).expect("metadata should succeed").ino()
    }

    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;

        #[repr(C)]
        #[allow(non_snake_case)]
        struct BY_HANDLE_FILE_INFORMATION {
            dwFileAttributes: u32,
            ftCreationTime: [u32; 2],
            ftLastAccessTime: [u32; 2],
            ftLastWriteTime: [u32; 2],
            dwVolumeSerialNumber: u32,
            nFileSizeHigh: u32,
            nFileSizeLow: u32,
            nNumberOfLinks: u32,
            nFileIndexHigh: u32,
            nFileIndexLow: u32,
        }

        extern "system" {
            fn GetFileInformationByHandle(
                hFile: *mut std::ffi::c_void,
                lpFileInformation: *mut BY_HANDLE_FILE_INFORMATION,
            ) -> i32;
        }

        let file = fs::File::open(path).expect("open should succeed");
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
        assert_ne!(ok, 0, "GetFileInformationByHandle failed");
        ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64)
    }
}

/// Verify the final archive is placed via rename (not copy) by checking that
/// the file identity of a pre-created temp file in the output directory differs
/// from the final archive — proving a new file was renamed into place rather
/// than data being copied into the existing file.
///
/// tempfile::persist() uses rename(2) / MoveFileExW which replaces the
/// directory entry atomically. Since the temp is in the same directory
/// (new_in(parent)), this is always a same-filesystem rename.
#[test]
fn test_archive_created_via_rename_not_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("hello.txt"), "Hello!").unwrap();

    let archive = tmp.path().join("out.zip");

    // Create a placeholder file at the archive path so we can observe
    // whether compress_directory replaces it (rename) vs overwrites in-place.
    fs::write(&archive, "placeholder").unwrap();
    let id_before = file_identity(&archive);

    compress_directory(
        &source,
        &archive,
        6,
        CompressionMethod::default(),
        &NoProgress,
    )
    .unwrap();

    let id_after = file_identity(&archive);

    // A rename replaces the directory entry with a new file (different identity).
    // An in-place overwrite/copy would keep the same identity.
    assert_ne!(
        id_before, id_after,
        "file identity should change after rename — archive should be a new file, \
         not the old file overwritten in-place (before={id_before}, after={id_after})"
    );
}
