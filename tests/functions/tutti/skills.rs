use super::*;

#[test]
fn a_skill_folder_is_copied_once_and_only_if_it_looks_like_one() {
    let base = std::env::temp_dir().join(format!("tutti-skills-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (project, source) = (base.join("p"), base.join("revisar"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(source.join("node_modules")).unwrap();
    std::fs::write(source.join("node_modules/x"), "").unwrap();
    assert!(import(&project, &source).is_err());
    std::fs::write(source.join("SKILL.md"), "# s").unwrap();
    let file = import(&project, &source).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# s");
    assert!(!file.parent().unwrap().join("node_modules").exists());
    assert!(import(&project, &source).is_err());
    let _ = std::fs::remove_dir_all(base);
}
