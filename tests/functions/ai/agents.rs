use super::*;

#[test]
fn splits_the_command_line_and_validates_new_agents() {
    assert_eq!(
        split_command(r#"mi-agente  --modo "con espacios" a\ b '' "#),
        ["mi-agente", "--modo", "con espacios", "a b", ""]
    );
    let sh = check_new("Mío", "/bin/sh -c ls", &[]).unwrap();
    assert_eq!((sh.command.as_str(), sh.args.len()), ("/bin/sh", 2));
    for (name, line) in [("x", ""), ("", "/bin/sh"), ("x", "/no/existe")] {
        assert!(check_new(name, line, &[]).is_err(), "{name} {line}");
    }
    assert!(check_new("x", "/bin/sh", &[sh]).is_err());
    let saved = json!([{ "name": "A", "command": "a" }, { "name": "sin comando" }]);
    assert_eq!(parse_custom(Some(saved)).len(), 1);
}
