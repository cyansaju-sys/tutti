use super::*;

fn spec() -> Spec {
    Spec {
        name: "srv".into(),
        command: "npx".into(),
        args: vec!["-y".into(), "pkg".into()],
        env: [("K".to_owned(), "v".to_owned())].into(),
        ..Spec::default()
    }
}

#[test]
fn commands_per_agent() {
    let line = |a| add_argv(a, &spec(), Scope::Global).join(" ");
    assert_eq!(
        line(Agent::Claude),
        "claude mcp add srv -s user -e K=v -- npx -y pkg"
    );
    assert_eq!(
        line(Agent::Gemini),
        "gemini mcp add -s user -e K=v srv npx -y pkg"
    );
    assert_eq!(
        line(Agent::Codex),
        "codex mcp add srv --env K=v -- npx -y pkg"
    );
    assert_eq!(
        line(Agent::Opencode),
        "opencode mcp add --global --env K=v srv -- npx -y pkg"
    );
    let mut bad = spec();
    bad.name = "a b".into();
    assert!(validate(&bad).is_err());
}

#[test]
fn editing_a_broken_file_does_not_wipe_it() {
    let file = std::env::temp_dir().join(format!("tutti-mcp-bad-{}.json", std::process::id()));
    std::fs::write(&file, "{ roto").unwrap();
    assert!(edit_servers(&file, "a", Some(json!({}))).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ roto");
    let _ = std::fs::remove_file(file);
}
