use super::*;

#[test]
fn removing_a_codex_server_keeps_the_rest() {
    let text = "model = \"x\"\n\n[mcp_servers.a]\ncommand = \"c\"\n\n[mcp_servers.a.env]\nK = \"1\"\n\n[mcp_servers.\"ab\"]\nurl = \"u\"\n";
    assert_eq!(
        without_codex_server(text, "a"),
        "model = \"x\"\n\n[mcp_servers.\"ab\"]\nurl = \"u\"\n"
    );
    assert_eq!(without_codex_server(text, "zz"), text);
}
