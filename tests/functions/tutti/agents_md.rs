use super::*;

#[test]
fn only_the_block_is_touched() {
    let project = std::env::temp_dir().join(format!("tutti-agents-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    let file = write(&project).unwrap();
    assert!(state(&project).up_to_date && !state(&project).own_content);
    remove(&project).unwrap();
    assert!(!file.exists());
    std::fs::write(&file, "# Mío\n").unwrap();
    write(&project).unwrap();
    // La carpeta pasa a ser `.agents`: el bloque queda desactualizado y se rehace en su sitio.
    std::fs::create_dir_all(project.join(".agents")).unwrap();
    let s = state(&project);
    assert!(s.has_block && !s.up_to_date && s.own_content);
    write(&project).unwrap();
    assert!(state(&project).up_to_date);
    assert_eq!(
        std::fs::read_to_string(&file)
            .unwrap()
            .matches(START)
            .count(),
        1
    );
    remove(&project).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Mío\n");
    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn a_new_tutti_folder_is_explained_in_agents_md_instead_of_a_readme() {
    let project = std::env::temp_dir().join(format!("tutti-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    let dir = crate::functions::tutti::ensure_dir(&project, "").unwrap();
    assert!(!dir.join("README.md").exists());
    assert!(state(&project).up_to_date);
    assert!(block(&project).contains("`.tutti/specs/`"));
    // Quitado el bloque, usar la carpeta no lo vuelve a poner.
    remove(&project).unwrap();
    crate::functions::tutti::ensure_dir(&project, "specs").unwrap();
    assert!(!project.join("AGENTS.md").exists());
    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn a_block_written_in_another_language_is_still_up_to_date() {
    let project = std::env::temp_dir().join(format!("tutti-lang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    for template in in_every_language("tpl.agentsBlock") {
        assert!(template.contains("{dir}/specs/"));
        std::fs::write(project.join("AGENTS.md"), block_with(&project, template)).unwrap();
        assert!(state(&project).up_to_date);
    }
    let _ = std::fs::remove_dir_all(project);
}
