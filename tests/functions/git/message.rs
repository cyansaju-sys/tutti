use super::*;

#[test]
fn only_the_conventional_title_is_kept() {
    let raw = "Claro:\n```\n\"fix(git): corrige el estado.\"\n```\ncuerpo";
    assert_eq!(clean(raw).as_deref(), Some("fix(git): corrige el estado"));
    assert_eq!(
        clean("feat!: cambia todo").as_deref(),
        Some("feat!: cambia todo")
    );
    assert_eq!(clean("hola: mundo"), None);
    assert_eq!(clean("feat(: roto"), None);
}

#[test]
fn rules_describe_the_staged_files() {
    let files = [('A', "src/a.rs".to_owned())];
    assert!(from_rules(&files).unwrap().starts_with("feat: "));
    let files = [('M', "README.md".to_owned()), ('M', "docs/x".to_owned())];
    assert!(from_rules(&files).unwrap().starts_with("docs: "));
    assert_eq!(from_rules(&[]), None);
}

#[test]
fn without_anything_staged_every_change_is_described() {
    let root = std::env::temp_dir().join(format!("tutti-message-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    run(&root, &["init", "-q"]).unwrap();
    std::fs::write(root.join("nuevo.rs"), "fn main() {}").unwrap();

    let (diff, files) = changes(&root).unwrap();
    assert!(diff.contains("nuevo.rs"));
    assert_eq!(files, [('A', "nuevo.rs".to_owned())]);
    // No se prepara nada por el camino.
    let staged = run(&root, &["diff", "--cached", "--name-only"]).unwrap();
    assert!(staged.trim().is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_session_id_looks_like_a_uuid_v4() {
    let id = new_session_id();
    let parts: Vec<usize> = id.split('-').map(str::len).collect();
    assert_eq!(parts, [8, 4, 4, 4, 12]);
    assert!(id.split('-').nth(2).unwrap().starts_with('4'));
    assert_ne!(id, new_session_id());
}
