use super::*;

#[test]
fn a_folder_is_the_project_and_a_file_opens_its_repository() {
    let dir = std::env::temp_dir().join(format!("tutti-cli-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/a.rs"), "").unwrap();
    let dir = dir.canonicalize().unwrap();
    assert_eq!(target(".", &dir).unwrap().project, dir);
    let file = target("src/a.rs", &dir).unwrap();
    assert_eq!(file.project, dir);
    assert_eq!(file.file, Some(dir.join("src/a.rs")));
    assert_eq!(target("nada", &dir), None);
    let _ = std::fs::remove_dir_all(dir);
}
