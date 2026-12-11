use super::*;

#[test]
fn tidy_trims_line_ends_and_keeps_one_final_newline() {
    let path = Path::new("a.txt");
    assert_eq!(tidy(path, "a  \n\tb \t\n\n\n"), "a\n\tb\n");
    assert_eq!(tidy(path, "a"), "a\n");
    assert_eq!(tidy(path, ""), "");
}

#[test]
fn markdown_keeps_its_trailing_spaces() {
    assert_eq!(tidy(Path::new("a.md"), "a  \nb  "), "a  \nb  ");
}

#[test]
fn a_file_without_formatter_is_only_tidied() {
    assert_eq!(format(Path::new("/tmp/x.unknown"), "a \n"), "a\n");
}

#[test]
fn the_cargo_edition_is_read_from_the_nearest_manifest() {
    let dir = std::env::temp_dir().join(format!("tutti-format-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nedition = \"2024\"\n").unwrap();
    assert_eq!(edition(&dir.join("src/main.rs")), Some("2024"));
    let _ = std::fs::remove_dir_all(dir);
}
