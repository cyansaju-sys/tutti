use super::*;

#[test]
fn lists_only_what_the_project_has() {
    let names = |features| -> Vec<String> {
        tools(features)
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let all = Features {
        notes: true,
        roles: true,
        powers: true,
    };
    assert_eq!(names(all), TOOL_NAMES);
    let none = Features::default();
    let hidden = NOTES_TOOLS.len() + ROLES_TOOLS.len() + POWERS_TOOLS.len();
    assert_eq!(names(none).len(), TOOL_NAMES.len() - hidden);
    for word in ["list_roles", "list_powers", "post_note"] {
        assert!(!instructions(none).contains(word), "{word}");
        assert!(instructions(all).contains(word), "{word}");
    }
}

#[test]
fn accepts_arguments_as_json_text() {
    assert_eq!(arguments(&json!("{\"a\":1}")), json!({ "a": 1 }));
    assert_eq!(arguments(&json!([1])), json!({}));
}
