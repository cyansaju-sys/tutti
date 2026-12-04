use super::*;

#[test]
fn variables_and_urls() {
    let var = |n: &str| (n == "A").then(|| "1".to_owned());
    assert_eq!(expand_vars("${A}-${B:-x}-${C}-${ no}", &var), "1-x--${ no}");
    assert_eq!(join_url("http://h/a/sse?x=1", "msg"), "http://h/a/msg");
    assert_eq!(join_url("http://h/a/sse", "/m?s=1"), "http://h/m?s=1");
    assert_eq!(join_url("http://h", "m"), "http://h/m");
}

/// Un servidor MCP de mentira en `sh`: contesta a initialize y a tools/list.
#[test]
fn probes_a_local_server() {
    let script = r#"read a; echo '{"jsonrpc":"2.0","id":1,"result":{}}'; read b; read c; printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"uno","description":"d\nmás"}]}}'"#;
    let spec = Spec {
        command: "sh".into(),
        args: vec!["-c".into(), script.to_owned()],
        ..Spec::default()
    };
    let p = probe(&spec, None);
    assert!(p.ok, "{}", p.message);
    assert_eq!(
        (p.tools[0].name.as_str(), p.tools[0].description.as_str()),
        ("uno", "d")
    );
    let broken = Spec {
        command: "sh".into(),
        args: vec!["-c".into(), "echo fallo >&2; exit 3".into()],
        ..Spec::default()
    };
    assert_eq!(probe(&broken, None).message, "fallo");
}
