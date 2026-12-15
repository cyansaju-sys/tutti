use super::*;

fn setup(tag: &str) -> (std::path::PathBuf, Vec<PathBuf>) {
    let root = std::env::temp_dir().join(format!("tutti-commands-{tag}-{}", std::process::id()));
    let (first, second) = (root.join("a"), root.join("b"));
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    std::fs::write(
        first.join("fix.md"),
        "---\ndescription: Arregla\nargument-hint: <bug>\n---\nArregla: $ARGUMENTS\n",
    )
    .unwrap();
    std::fs::write(second.join("fix.md"), "otro").unwrap();
    std::fs::write(second.join("plain.md"), "Revisa todo").unwrap();
    (root, vec![first, second])
}

#[test]
fn lists_each_name_once_with_its_header() {
    let (root, dirs) = setup("list");
    let list = list_in(&dirs);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "fix");
    assert_eq!(list[0].description, "Arregla");
    assert_eq!(list[0].hint, "<bug>");
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn expands_arguments_and_respects_priority() {
    let (root, dirs) = setup("expand");
    assert_eq!(
        expand_in(&dirs, "/fix el login").as_deref(),
        Some("Arregla: el login")
    );
    assert_eq!(expand_in(&dirs, "/plain").as_deref(), Some("Revisa todo"));
    assert_eq!(
        expand_in(&dirs, "/plain y más").as_deref(),
        Some("Revisa todo\n\ny más")
    );
    assert_eq!(expand_in(&dirs, "/nope"), None);
    assert_eq!(expand_in(&dirs, "/../x"), None);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn scripts_are_listed_and_their_output_is_read() {
    let root = std::env::temp_dir().join(format!("tutti-commands-script-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("hi.sh"),
        "# description: Saluda\necho '{\"message\":\"hola\"}'\n",
    )
    .unwrap();
    let dirs = vec![root.clone()];
    let list = list_in(&dirs);
    assert_eq!(
        (list[0].name.as_str(), list[0].description.as_str()),
        ("hi", "Saluda")
    );
    let script = script_in(&dirs, "/hi x").unwrap();
    let outcome = script.execute(&root, "{}", true);
    assert_eq!(outcome.message.as_deref(), Some("hola"));
    assert_eq!(parse("texto", true).send.as_deref(), Some("texto"));
    std::fs::remove_dir_all(root).ok();
}
