use std::io::{Read, Write};
use std::net::TcpStream;

use super::*;

pub fn hub() -> Hub {
    let hub = Hub::listen(Arc::new(|| {})).unwrap();
    for (id, command) in [("a1", "claude"), ("a2", "codex")] {
        let agent = Agent {
            name: command.into(),
            command: command.into(),
            path: command.into(),
            args: Vec::new(),
            custom: false,
        };
        hub.register(id, &agent, Path::new("/nowhere"), session::tests::fake(10));
    }
    hub
}

/// Una petición HTTP al servidor; devuelve la respuesta entera.
fn post(hub: &Hub, token: &str, caller: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", hub.0.port)).unwrap();
    let request = format!(
        "POST /mcp/{caller} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply);
    reply
}

#[test]
fn the_server_requires_its_key() {
    let hub = hub();
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    assert!(post(&hub, "wrong", "a1", ping).starts_with("HTTP/1.1 401"));
    let reply = post(&hub, hub.token(), "a1", ping);
    assert!(reply.starts_with("HTTP/1.1 200") && reply.contains("\"result\":{}"));
    let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert!(post(&hub, hub.token(), "a1", note).starts_with("HTTP/1.1 202"));
    assert!(hub.state().connected.contains("a1"));
}

#[test]
fn a_task_goes_through_question_answer_and_report() {
    let hub = hub();
    let me = hub.me("a1").unwrap();
    let wanted = Delegation {
        task: "build it".into(),
        ..Delegation::default()
    };
    hub.record(&me, "a2", "codex", "codex", &wanted);

    hub.call("ask_leader", &json!({ "question": "which?" }), "a2")
        .unwrap();
    let updates = hub.call("get_updates", &json!({}), "a1").unwrap();
    assert!(updates["updates"][0].as_str().unwrap().contains("which?"));
    let answer = json!({ "agent_id": "a2", "answer": "this" });
    assert!(hub.call("answer_agent", &answer, "a2").is_err());
    hub.call("answer_agent", &answer, "a1").unwrap();

    let report = json!({ "status": "done", "summary": "built", "files_changed": ["a.rs"] });
    hub.call("report_done", &report, "a2").unwrap();
    hub.check_tasks();
    let updates = hub.call("get_updates", &json!({}), "a1").unwrap();
    assert!(updates["updates"][0].as_str().unwrap().contains("a.rs"));
    let out = hub
        .call("wait_agent", &json!({ "agent_id": "a2" }), "a1")
        .unwrap();
    assert_eq!(out["finished"], true);
    assert_eq!(out["report"]["summary"], "built");
}

#[test]
fn closing_the_caller_leaves_the_notice_to_the_leader() {
    let hub = hub();
    hub.state().notify("a9", "hello".into());
    assert_eq!(hub.state().inbox["a1"].1, ["hello"]);
    hub.unregister("a1");
    assert!(hub.state().inbox.is_empty());
}

#[test]
fn limits_how_many_work_at_once() {
    let hub = hub();
    let me = hub.me("a1").unwrap();
    hub.record(&me, "a2", "codex", "codex", &Delegation::default());
    assert!(hub.state().over_limit(None, 1).is_some());
    assert!(hub.state().over_limit(Some("a2"), 1).is_none());
    assert!(hub.state().over_limit(None, 0).is_none());
}
