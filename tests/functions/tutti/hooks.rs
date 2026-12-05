use super::*;

#[test]
fn toggling_keeps_the_rest_of_the_file() {
    let file = std::env::temp_dir().join(format!("tutti-hooks-{}.json", std::process::id()));
    std::fs::write(
            &file,
            r#"{"version":"v1","hooks":[{"name":"a","trigger":"Stop","action":{"type":"agent","prompt":"p"},"confirm":true},{"trigger":"Nope"}]}"#,
        )
        .unwrap();
    set_enabled(&file, 0, false).unwrap();
    let content = std::fs::read_to_string(&file).unwrap();
    let hooks = parse(&file, &content);
    assert!(!hooks[0].enabled && !hooks[0].supported && hooks[0].error.is_none());
    assert_eq!(hooks[1].name, "#2");
    assert!(hooks[1].error.is_some());
    // El orden de las claves no cambia.
    assert!(content.find("\"version\"") < content.find("\"hooks\""));
    assert!(content.contains("\"confirm\": true"));
    let mut fields = Map::new();
    fields.insert("name".into(), "b".into());
    replace(&file, 0, fields).unwrap();
    assert_eq!(read(&file, 0).unwrap()["name"], "b");
    assert_eq!(read(&file, 0).unwrap()["enabled"], false);
    assert!(set_enabled(&file, 5, true).is_err());
    let _ = std::fs::remove_file(file);
}
