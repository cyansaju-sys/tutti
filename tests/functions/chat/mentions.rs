use super::*;

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tutti-mentions-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(".tutti/specs/login")).unwrap();
    std::fs::create_dir_all(dir.join(".tutti/docs/reference")).unwrap();
    std::fs::write(dir.join(".tutti/docs/reference/api.md"), "# API").unwrap();
    dir
}

#[test]
fn each_mention_adds_where_to_read_it() {
    let dir = project("expand");
    let expanded = expand(
        &dir,
        "haz #spec:login y mira #doc:reference/api #spec:login",
    );
    assert!(expanded.starts_with("haz #spec:login"));
    assert_eq!(expanded.matches("- Spec «login»").count(), 1);
    assert!(expanded.contains(".tutti/docs/reference/api.md"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_does_not_exist_stays_as_written() {
    let dir = project("missing");
    for text in ["#spec:nada", "# titulo", "#doc:../../etc/passwd", "#otro:x"] {
        assert_eq!(expand(&dir, text), text);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lists_what_the_project_has() {
    let dir = project("items");
    assert_eq!(items(&dir, Group::Specs)[0].name, "login");
    assert_eq!(items(&dir, Group::Docs)[0].name, "reference/api");
    let _ = std::fs::remove_dir_all(dir);
}
