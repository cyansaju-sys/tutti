use super::*;

#[test]
fn status_reads_columns_and_renames() {
    let files = parse_status("M  a.rs\0 M b.rs\0?? c d.rs\0R  new.rs\0old.rs\0UU e.rs\0");
    let codes: String = files.iter().map(|f| f.code).collect();
    assert_eq!(codes, "MMURC");
    assert!(files[0].staged() && !files[0].unstaged());
    assert!(!files[1].staged() && files[1].unstaged());
    assert!(files[2].untracked() && !files[2].staged());
    assert_eq!(files[3].path, "new.rs");
}

/// De principio a fin contra un repositorio de verdad.
#[test]
fn works_against_a_real_repository() {
    let root = std::env::temp_dir().join(format!("tutti-git-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let git = |args: &[&str]| run(&root, args).unwrap();
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "prueba@ejemplo.test"]);
    git(&["config", "user.name", "Prueba"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["config", "core.hooksPath", ".sin-hooks"]);

    // Sin ningún commit: preparar y quitar de lo preparado.
    write("a.txt", "uno\ndos\n");
    let paths = vec!["a.txt".to_owned()];
    stage(&root, &paths).unwrap();
    unstage(&root, &paths).unwrap();
    assert!(status(&root).unwrap().files[0].untracked());
    commit(&root, "primero", false).unwrap();
    let s = status(&root).unwrap();
    assert_eq!((s.branch.as_str(), s.files.len()), ("main", 0));
    assert!(!s.has_remote && !s.has_upstream);

    // Un cambio: marcas, autores, contenido anterior y descartar.
    write("a.txt", "uno\nDOS\n");
    let (marks, blame) = file_info(&root.join("a.txt"));
    assert_eq!(marks[&2], Mark::Modified);
    let blame = blame.unwrap();
    assert!(blame.line(0).unwrap().mine && blame.line(1).unwrap().uncommitted);
    assert_eq!(show(&root, "HEAD", "a.txt").unwrap(), "uno\ndos\n");
    discard(&root, &paths, &[]).unwrap();
    assert!(status(&root).unwrap().files.is_empty());

    // Dos ramas que tocan la misma línea: conflicto, cancelar y resolver.
    branches::create(&root, "otra", None).unwrap();
    write("a.txt", "uno\nde otra\n");
    commit(&root, "en otra", false).unwrap();
    branches::checkout(&root, "main", false).unwrap();
    write("a.txt", "uno\nde main\n");
    commit(&root, "en main", false).unwrap();
    let commits = history::log(&root);
    assert_eq!(commits.len(), 3);
    let other = commits.iter().find(|c| c.subject == "en otra").unwrap();
    assert_eq!(history::changed(&root, other)[0].path, "a.txt");
    let merge = history::Operation::Merge {
        no_ff: false,
        squash: false,
        no_commit: false,
    };
    assert!(history::operate(&root, &merge, other).is_err());
    assert_eq!(status(&root).unwrap().files[0].code, 'C');
    let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
    let found = conflicts::find(&text);
    let resolved = conflicts::resolve(&text, &found[0], conflicts::Choice::Incoming);
    assert_eq!(resolved, "uno\nde otra\n");
    abort_operation(&root).unwrap();
    assert!(status(&root).unwrap().files.is_empty());

    let names: Vec<String> = branches::list(&root)
        .unwrap()
        .into_iter()
        .map(|b| b.name)
        .collect();
    assert!(names.contains(&"main".to_owned()) && names.contains(&"otra".to_owned()));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn marks_from_hunk_headers() {
    let marks = parse_marks("@@ -1 +1 @@\n@@ -4,0 +5,2 @@ fn x\n@@ -9,2 +10,0 @@\n");
    assert_eq!(marks[&1], Mark::Modified);
    assert_eq!((marks[&5], marks[&6]), (Mark::Added, Mark::Added));
    assert_eq!(marks[&10], Mark::Deleted);
}

/// Preparar, quitar y descartar un solo bloque con `git apply`.
#[test]
fn applies_single_hunks() {
    let root = std::env::temp_dir().join(format!("tutti-hunk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let git = |args: &[&str]| run(&root, args).unwrap();
    git(&["init", "-q"]);
    git(&["config", "user.email", "t@t"]);
    git(&["config", "user.name", "t"]);
    let base = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
    std::fs::write(root.join("f.txt"), base).unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "base"]);
    let edited = "uno\n2\n3\n4\n5\n6\n7\n8\nnueve\n";
    std::fs::write(root.join("f.txt"), edited).unwrap();

    // Prepara solo el primer bloque.
    apply_hunk(&root, "f.txt", base, edited, 0, HunkAction::Stage).unwrap();
    assert_eq!(
        show(&root, "", "f.txt").unwrap(),
        "uno\n2\n3\n4\n5\n6\n7\n8\n9\n"
    );

    // Lo quita otra vez.
    let staged = show(&root, "", "f.txt").unwrap();
    apply_hunk(&root, "f.txt", base, &staged, 0, HunkAction::Unstage).unwrap();
    assert_eq!(show(&root, "", "f.txt").unwrap(), base);

    // Descarta el último bloque del disco; el primero se queda.
    apply_hunk(&root, "f.txt", base, edited, 1, HunkAction::Discard).unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("f.txt")).unwrap(),
        "uno\n2\n3\n4\n5\n6\n7\n8\n9\n"
    );
    let _ = std::fs::remove_dir_all(&root);
}
