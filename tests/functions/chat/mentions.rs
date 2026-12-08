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

#[test]
fn only_what_is_outside_the_project_needs_to_be_readable() {
    let dir = project("readable");
    std::fs::create_dir_all(dir.join(".tutti/skills")).unwrap();
    assert!(readable_dirs(&dir).iter().all(|d| !d.starts_with(&dir)));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn finds_the_mentions_to_highlight() {
    let text = "mira @src/año.rs y #spec:login, no a@b.com ni # ni @ ni #otro:x";
    let found: Vec<&str> = spans(text).into_iter().map(|s| &text[s]).collect();
    assert_eq!(found, ["@src/año.rs", "#spec:login,"]);
}

#[test]
fn marks_the_columns_of_a_terminal_row() {
    let row: Vec<char> = "│ @año.rs @@ -1".chars().collect();
    let marked: String = row
        .iter()
        .zip(columns(&row))
        .filter_map(|(c, on)| on.then_some(*c))
        .collect();
    assert_eq!(marked, "@año.rs");
}
