use super::*;

#[test]
fn names_what_is_open_and_the_project() {
    let project = Some(Path::new("/code/tutti"));
    assert_eq!(window_title(Some("main.rs"), project), "main.rs - tutti");
    assert_eq!(window_title(None, project), "Tutti - tutti");
    assert_eq!(window_title(Some("main.rs"), None), "main.rs - Tutti");
    assert_eq!(window_title(Some(""), None), "Tutti");
}

#[test]
fn long_names_are_cut() {
    let title = window_title(Some(&"á".repeat(80)), None);
    assert_eq!(title, format!("{}… - Tutti", "á".repeat(60)));
}
