use super::*;

fn entry() -> Entry {
    Entry {
        url: "http://127.0.0.1:1/mcp/a1".into(),
        token: "secret".into(),
    }
}

#[test]
fn claude_gets_the_task_first_and_the_server() {
    let launch = build(
        "claude",
        Some(&entry()),
        Some("do it"),
        &["-v".into()],
        2,
        None,
    );
    assert_eq!(launch.args[..3], ["do it", "-v", "--mcp-config"]);
    assert!(launch.args[3].contains("\"tutti\""));
    assert!(launch.args.contains(&"mcp__tutti__delegate_task".into()));
}

#[test]
fn codex_keeps_the_key_out_of_the_arguments() {
    let launch = build("codex", Some(&entry()), Some("do it"), &[], 2, None);
    assert!(!launch.args.iter().any(|a| a.contains("secret")));
    assert!(!launch.args.contains(&"do it".into()));
    assert_eq!(
        launch.env,
        [("TUTTI_MCP_TOKEN".into(), "secret".to_owned())]
    );
}

#[test]
fn opencode_depends_on_its_version() {
    let new = build("opencode", Some(&entry()), None, &[], 2, None);
    assert_eq!(new.args, ["--standalone"]);
    assert!(new.env[0].1.contains("\"servers\""));
    let old = build("opencode", Some(&entry()), None, &[], 1, None);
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

/// Una carpeta con este `.mcp.json`; se borra al terminar la prueba.
fn project_with(name: &str, mcp: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tutti-launch-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".mcp.json"), mcp).unwrap();
    dir
}

#[test]
fn opencode_receives_the_servers_of_mcp_json() {
    let dir = project_with(
        "servers",
        r#"{"mcpServers":{
            "local":{"command":"npx","args":["-y","x"],"env":{"A":"1"}},
            "remote":{"url":"https://x/mcp","headers":{"H":"v"}}}}"#,
    );
    // Con el servidor de tareas: van juntos, y el de Tutti no pisa a los del proyecto.
    let with = build("opencode", Some(&entry()), None, &[], 2, Some(&dir));
    let config: Value = serde_json::from_str(&with.env[0].1).unwrap();
    let servers = &config["mcp"]["servers"];
    assert_eq!(servers["local"]["command"], json!(["npx", "-y", "x"]));
    assert_eq!(servers["local"]["environment"]["A"], "1");
    assert_eq!(servers["remote"]["url"], "https://x/mcp");
    assert!(servers["tutti"].is_object());
    // Sin él (orquestación apagada) también los recibe, y con su propio servicio.
    let without = build("opencode", None, None, &[], 2, Some(&dir));
    assert_eq!(without.args, ["--standalone"]);
    let config: Value = serde_json::from_str(&without.env[0].1).unwrap();
    assert!(
        config["mcp"]["servers"]["local"].is_object()
            && config["mcp"]["servers"]["tutti"].is_null()
    );
    // La 1.x los declara directamente bajo `mcp`.
    let old = build("opencode", None, None, &[], 1, Some(&dir));
    assert!(old.args.is_empty());
    let config: Value = serde_json::from_str(&old.env[0].1).unwrap();
    assert!(config["mcp"]["local"].is_object());
    // Los demás agentes no cambian.
    assert!(
        build("claude", None, None, &[], 2, Some(&dir))
            .env
            .is_empty()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn opencode_without_mcp_json_is_left_alone() {
    let dir = std::env::temp_dir().join(format!("tutti-launch-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let launch = build("opencode", None, None, &[], 2, Some(&dir));
    assert!(launch.args.is_empty() && launch.env.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}
