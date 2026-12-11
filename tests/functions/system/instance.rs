use super::*;

#[test]
fn the_second_one_to_ask_finds_the_lock_taken() {
    let dir = std::env::temp_dir().join(format!("tutti-instance-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lock = dir.join("instance.lock");
    let first = take(&lock);
    assert!(first.is_some());
    assert!(take(&lock).is_none());
    // Al soltarlo, otra ventana puede ser la primera.
    drop(first);
    assert!(take(&lock).is_some());
    let _ = std::fs::remove_dir_all(dir);
}
