use ripzip::fs_utils::validate_extract_path;

#[test]
fn test_reject_dot_dot_attack() {
    assert!(validate_extract_path("../etc/passwd").is_err());
    assert!(validate_extract_path("../../etc/shadow").is_err());
    assert!(validate_extract_path("foo/../../../etc/passwd").is_err());
}

#[test]
fn test_reject_absolute_unix_path() {
    assert!(validate_extract_path("/etc/passwd").is_err());
    assert!(validate_extract_path("/tmp/evil").is_err());
}

#[test]
fn test_reject_absolute_windows_path() {
    assert!(validate_extract_path("C:\\Windows\\System32\\evil.dll").is_err());
    assert!(validate_extract_path("D:evil.txt").is_err());
    assert!(validate_extract_path("\\\\server\\share\\file").is_err());
}

#[test]
fn test_reject_backslash_traversal() {
    assert!(validate_extract_path("..\\etc\\passwd").is_err());
    assert!(validate_extract_path("foo\\..\\..\\etc\\passwd").is_err());
}

#[test]
fn test_reject_empty_path() {
    assert!(validate_extract_path("").is_err());
}

#[test]
fn test_accept_safe_paths() {
    assert!(validate_extract_path("file.txt").is_ok());
    assert!(validate_extract_path("dir/file.txt").is_ok());
    assert!(validate_extract_path("a/b/c/d/e.txt").is_ok());
    assert!(validate_extract_path("dir/").is_ok());
    assert!(validate_extract_path(".hidden").is_ok());
    assert!(validate_extract_path("dir/.hidden").is_ok());
}

#[test]
fn test_accept_current_dir_prefix() {
    // "./file.txt" should be OK — it's just a current-directory reference
    assert!(validate_extract_path("./file.txt").is_ok());
    assert!(validate_extract_path("./dir/file.txt").is_ok());
}

#[test]
fn test_reject_mixed_separator_attacks() {
    assert!(validate_extract_path("foo/..\\..\\etc\\passwd").is_err());
}

#[test]
fn test_reject_dot_dot_only() {
    assert!(validate_extract_path("..").is_err());
}
