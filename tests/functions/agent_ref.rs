use super::*;

#[test]
fn references_are_relative_and_only_some_agents_get_the_at() {
    let root = Path::new("/p");
    assert_eq!(
        reference("claude", root, Path::new("/p/src/a.rs")),
        "@src/a.rs"
    );
    assert_eq!(
        reference("aider", root, Path::new("/p/mi doc.md")),
        "\"mi doc.md\""
    );
}

#[test]
fn a_selection_carries_its_lines_and_code() {
    let (root, file) = (Path::new("/p"), Path::new("/p/a.rs"));
    let text = selection("claude", root, file, (2, 3), "let a = 1;\nlet b = 2;\n");
    assert_eq!(text, "@a.rs:2-3\n```rs\nlet a = 1;\nlet b = 2;\n```\n");
    assert_eq!(selection("claude", root, file, (4, 4), "  "), "@a.rs:4 ");
    let long = "x\n".repeat(201);
    assert_eq!(
        selection("claude", root, file, (1, 201), &long),
        "@a.rs:1-201 "
    );
}
