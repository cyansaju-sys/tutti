use super::*;

#[test]
fn keeps_multiline_notes_together() {
    let dir = std::env::temp_dir().join(format!("tutti-notes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    append(&dir, "Claude (a1)", "first\nsecond").unwrap();
    append(&dir, "Codex (a2)", "other").unwrap();
    let all = read(&dir, 30);
    assert_eq!(all.len(), 2);
    assert!(all[0].ends_with("Claude (a1): first\nsecond"));
    assert_eq!(read(&dir, 1), all[1..]);
    std::fs::remove_dir_all(dir).unwrap();
}
