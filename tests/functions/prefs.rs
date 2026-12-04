use super::*;

#[test]
fn executables_are_found_by_name_or_path() {
    assert!(resolve_executable("sh").is_some());
    assert!(resolve_executable("/bin/sh").is_some());
    assert!(resolve_executable("no-existe-este-programa").is_none());
    assert!(resolve_executable("/etc/hostname").is_none());
    assert!(resolve_executable("  ").is_none());
}
