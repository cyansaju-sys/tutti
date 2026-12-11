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
    for text in ["# titulo", "#doc:../../etc/passwd", "#otro:x"] {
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

#[test]
fn missing_specs_docs_and_steering_can_be_created_from_the_list() {
    let dir = project("create");
    assert!(can_create(Group::Specs) && !can_create(Group::Roles));
    assert_eq!(
        new_name(Group::Specs, "Login con Google"),
        "login-con-google"
    );
    assert_eq!(new_name(Group::Docs, "guia rapida"), "how-to/guia-rapida");
    assert_eq!(new_name(Group::Docs, "reference/cli"), "reference/cli");
    assert_eq!(new_name(Group::Roles, "algo"), "");

    create(&dir, Group::Specs, "pagos").unwrap();
    create(&dir, Group::Docs, "reference/cli").unwrap();
    create(&dir, Group::Steering, "estilo").unwrap();
    assert!(dir.join(".tutti/specs/pagos/tasks.md").is_file());
    assert!(dir.join(".tutti/docs/reference/cli.md").is_file());
    assert!(dir.join(".tutti/steering/estilo.md").is_file());
    // No pisa lo que ya existe.
    assert!(create(&dir, Group::Steering, "estilo").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn agent_config_folders_are_recognised() {
    assert!(is_agent_config(".tutti/"));
    assert!(is_agent_config(".tutti/specs/login"));
    assert!(is_agent_config(".agents/skills"));
    assert!(!is_agent_config("src/.tutti"));
    assert!(!is_agent_config(".tuttifoo"));
}

#[test]
fn a_missing_steering_is_created_once_when_the_message_is_expanded() {
    let dir = project("expand-create");
    let text = "crea #steering:estilo-nuevo con eso";
    let first = expand(&dir, text);
    assert!(dir.join(".tutti/steering/estilo-nuevo.md").is_file());
    assert!(first.contains("Acaba de crearse vacío"));
    // La segunda vez ya existe: se describe sin crear nada más.
    assert!(!expand(&dir, text).contains("Acaba de crearse"));
    // Un nombre que no sería el de un archivo válido no crea nada.
    expand(&dir, "#steering:Mal Nombre");
    assert_eq!(
        std::fs::read_dir(dir.join(".tutti/steering"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn steering_is_listed_and_mentioned_without_extension() {
    let dir = project("steering-stem");
    std::fs::create_dir_all(dir.join(".tutti/steering")).unwrap();
    std::fs::write(dir.join(".tutti/steering/estilo.md"), "uso tabs").unwrap();
    let names: Vec<String> = items(&dir, Group::Steering)
        .into_iter()
        .map(|i| i.name)
        .collect();
    assert_eq!(names, ["estilo"]);
    assert!(expand(&dir, "#steering:estilo").contains(".tutti/steering/estilo.md"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn missing_specs_and_docs_are_created_once_when_the_message_is_expanded() {
    let dir = project("expand-create-all");
    let out = expand(&dir, "haz #spec:pagos y lee #doc:how-to/cli");
    assert!(dir.join(".tutti/specs/pagos/tasks.md").is_file());
    assert!(dir.join(".tutti/docs/how-to/cli.md").is_file());
    assert_eq!(out.matches("Acaba de crearse vacío").count(), 2);
    let again = expand(&dir, "haz #spec:pagos y lee #doc:how-to/cli");
    assert!(!again.contains("Acaba de crearse"));
    let _ = std::fs::remove_dir_all(dir);
}
