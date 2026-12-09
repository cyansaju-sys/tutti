use super::*;

fn check(name: &str, text: &str) -> Vec<Problem> {
    find(&[], std::iter::once((Path::new(name), text)))
}

#[test]
fn json_with_comments_and_trailing_commas_is_valid() {
    let text = "{\n  // nota\n  \"a\": [1, 2,], /* x */\n  \"b\": \"//,}\",\n}\n";
    assert!(check("a.json", text).is_empty());
}

#[test]
fn broken_json_reports_its_line() {
    let found = check("a.json", "{\n  \"a\": 1\n  \"b\": 2\n}");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].line, Some(3));
}

#[test]
fn conflict_markers_are_errors() {
    let found = check("a.rs", "x\n<<<<<<< HEAD\ny\n");
    assert_eq!(found[0].line, Some(2));
}
