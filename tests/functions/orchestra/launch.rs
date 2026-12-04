use super::*;

fn entry() -> Entry {
    Entry {
        url: "http://127.0.0.1:1/mcp/a1".into(),
        token: "secret".into(),
    }
}

#[test]
fn claude_gets_the_task_first_and_the_server() {
    let launch = build("claude", Some(&entry()), Some("do it"), &["-v".into()], 2);
    assert_eq!(launch.args[..3], ["do it", "-v", "--mcp-config"]);
    assert!(launch.args[3].contains("\"tutti\""));
    assert!(launch.args.contains(&"mcp__tutti__delegate_task".into()));
}

#[test]
fn codex_keeps_the_key_out_of_the_arguments() {
    let launch = build("codex", Some(&entry()), Some("do it"), &[], 2);
    assert!(!launch.args.iter().any(|a| a.contains("secret")));
    assert!(!launch.args.contains(&"do it".into()));
    assert_eq!(
        launch.env,
        [("TUTTI_MCP_TOKEN".into(), "secret".to_owned())]
    );
}

#[test]
fn opencode_depends_on_its_version() {
    let new = build("opencode", Some(&entry()), None, &[], 2);
    assert_eq!(new.args, ["--standalone"]);
    assert!(new.env[0].1.contains("\"servers\""));
    let old = build("opencode", Some(&entry()), None, &[], 1);
    assert!(old.args.is_empty() && !old.env[0].1.contains("\"servers\""));
    assert_eq!(parse_major("opencode v1.4.2"), 1);
    assert_eq!(parse_major("?"), 2);
}

#[test]
fn bridge_registration_keeps_the_rest_and_the_disabled_flag() {
    let config = serde_json::from_str(
        r#"{"mcpServers":{"other":{"command":"x"},"tutti":{"command":"old","disabled":true}}}"#,
    )
    .unwrap();
    let next = with_bridge(config, "/bin/tutti").unwrap();
    assert_eq!(next["mcpServers"]["other"]["command"], "x");
    assert_eq!(next["mcpServers"]["tutti"]["disabled"], true);
    assert!(with_bridge(next, "/bin/tutti").is_none());
}

#[test]
fn only_the_bridge_copy_leaves_codex_config() {
    let copy = "model = \"x\"\n\n[mcp_servers.tutti]\ncommand = \"node\"\nargs = [\"/a/mcp-bridge.mjs\"]\n\n[mcp_servers.other]\ncommand = \"y\"\n";
    let next = without_bridge_copy(copy).unwrap();
    assert!(!next.contains("tutti") && next.contains("[mcp_servers.other]"));
    assert!(without_bridge_copy("[mcp_servers.tutti]\ncommand = \"mine\"\n").is_none());
}

#[test]
fn reads_the_screen() {
    assert!(awaiting_input("Do you want to proceed?\n 1. Yes"));
    assert!(!awaiting_input("compiling…"));
    assert!(task_shown("│ Fix the\n│ login bug │", "Fix the login bug"));
    assert!(!task_shown("", "Fix"));
}
