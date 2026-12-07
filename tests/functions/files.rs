use super::*;

#[test]
fn operations_never_overwrite() {
    let root = std::env::temp_dir().join(format!("tutti-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    assert!(create(&root, "../fuera", false).is_err());
    let nested = create(&root, "x/y/z.txt", false).unwrap();
    assert!(nested.is_file());
    assert!(create(&root, "x/y/z.txt", false).is_err());
    assert!(create(&root, "x/y/z.txt/q", false).is_err());
    assert!(create(&root, "x//q", false).is_err());
    assert!(create(&root, "x/../q", false).is_err());
    assert!(create(&root, "w/v", true).unwrap().is_dir());
    let dir = create(&root, "carpeta", true).unwrap();
    let file = create(&root, "a.txt", false).unwrap();
    std::fs::write(&file, "hola").unwrap();
    assert!(create(&root, "a.txt", false).is_err());

    let copy = copy_into(&file, &root).unwrap();
    assert_eq!(file_name(&copy), "a (2).txt");
    assert!(rename(&copy, "a.txt").is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "hola");

    let moved = move_into(&file, &dir).unwrap();
    assert!(moved.is_file() && !file.exists());
    assert!(move_into(&dir, &dir).is_err());
    assert!(copy_into(&dir, &dir).is_err());
    let twin = copy_into(&dir, &root).unwrap();
    assert!(twin.join("a.txt").is_file());

    assert_eq!(outermost(&[moved, dir.clone(), twin.clone()]), [dir, twin]);
    std::fs::remove_dir_all(&root).unwrap();
}
