use super::*;

#[test]
fn arguments_and_pairs() {
    assert_eq!(split_args(r#"-y "a b" '' c"#), ["-y", "a b", "", "c"]);
    let pairs = parse_pairs("Authorization: Bearer x:y\nsin separador", &[": ", ":"]);
    assert_eq!(pairs["Authorization"], "Bearer x:y");
    assert_eq!(pairs.len(), 1);
    assert_eq!(mask("API_KEY", "abc", false), "••••");
    assert_eq!(mask("HOST", "abc", false), "abc");
}

#[test]
fn reads_codex_and_opencode_files() {
    let dir = std::env::temp_dir().join(format!("tutti-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let toml = dir.join("config.toml");
    std::fs::write(
            &toml,
            "model = \"x\"\n[mcp_servers.a]\ncommand = \"npx\"\nargs = [\"-y\"]\n[mcp_servers.b]\nurl = \"https://b\"\n[mcp_servers.b.http_headers]\nX = \"1\"\n",
        )
        .unwrap();
    let found = codex_entries(&toml);
    assert_eq!(command_line(&found[0].1), ["npx", "-y"]);
    assert_eq!(found[1].1["headers"]["X"], "1");
    let json = dir.join("opencode.json");
    std::fs::write(
        &json,
        r#"{"mcp":{"servers":{"n":{"command":["a","b"]}},"o":{"type":"remote","url":"u"}}}"#,
    )
    .unwrap();
    let names: Vec<String> = opencode_entries(&json).into_iter().map(|e| e.0).collect();
    assert_eq!(names, ["n", "o"]);
    let _ = std::fs::remove_dir_all(dir);
}
