use super::*;

#[test]
fn matchers_work_on_the_relative_path() {
    assert!(matches("", "a.rs"));
    assert!(matches(r"^src/.*\.rs$", "src/a.rs"));
    assert!(!matches(r"\.ts$", "src/a.rs"));
    assert!(!matches("(", "src/a.rs"));
}

#[cfg(unix)]
#[test]
fn a_command_gets_the_file_and_reports_how_it_ended() {
    let dir = std::env::temp_dir().join(format!("tutti-hookrun-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let limit = Duration::from_secs(10);
    run_command(
        &dir,
        "h",
        "cat > in.json; echo $TUTTI_HOOK_FILE > name",
        "a.rs",
        limit,
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("name")).unwrap(), "a.rs\n");
    assert!(
        std::fs::read_to_string(dir.join("in.json"))
            .unwrap()
            .contains("PostFileSave")
    );
    let error = run_command(&dir, "h", "echo boom >&2; exit 2", "a.rs", limit).unwrap_err();
    assert_eq!(error, "boom");
    let slow = run_command(&dir, "h", "sleep 5", "a.rs", Duration::from_millis(100));
    assert!(slow.is_err());
    let _ = std::fs::remove_dir_all(dir);
}
