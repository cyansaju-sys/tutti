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
