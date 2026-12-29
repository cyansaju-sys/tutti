use std::sync::mpsc::{Receiver, Sender};

use super::*;

/// Un chat con un puente de mentira: lo enviado se lee de un canal y las respuestas se meten por otro.
fn connected() -> (Chat, Receiver<Value>, Sender<Option<Value>>) {
    let (client, sent, answers) = Client::fake();
    let chat = Chat {
        client: Some(client),
        project: Some("/p".into()),
        ..Chat::default()
    };
    (chat, sent, answers)
}

fn sync(chat: &mut Chat) {
    let wake: Wake = std::sync::Arc::new(|| {});
    chat.sync(Some(Path::new("/p")), &wake);
}

#[test]
fn ignores_events_of_an_earlier_turn() {
    let (mut chat, _sent, answers) = connected();
    chat.run = 2;
    chat.conversation.running = true;
    for run in [1, 2] {
        let event = json!({ "event": { "run": run, "kind": "error", "message": run.to_string() } });
        answers.send(Some(event)).unwrap();
    }
    sync(&mut chat);
    assert_eq!(chat.conversation.messages.len(), 1);
    assert_eq!(chat.conversation.messages[0].text, "2");
}

#[test]
fn messages_written_while_answering_wait_their_turn() {
    let (mut chat, sent, _answers) = connected();
    chat.conversation.running = true;
    chat.send("uno");
    chat.send("dos");
    assert_eq!(chat.queued(), ["uno", "dos"]);
    assert!(sent.try_recv().is_err());

    chat.stop();
    assert!(chat.queued().is_empty());
    assert_eq!(sent.try_recv().unwrap()["method"], "chatCancel");
}

#[test]
fn answers_a_permission_once() {
    let (mut chat, sent, _answers) = connected();
    chat.run = 4;
    chat.conversation
        .apply(&json!({ "kind": "permission", "id": "7", "tool": "Bash", "input": "ls" }));
    chat.answer("7", false, false);
    chat.answer("7", true, false);
    let request = sent.try_recv().unwrap();
    assert_eq!(request["method"], "chatAnswer");
    assert_eq!(request["params"]["run"], 4);
    assert_eq!(request["params"]["allow"], false);
    assert!(sent.try_recv().is_err());
}

#[test]
fn a_dead_bridge_stops_the_answer() {
    let (mut chat, _sent, answers) = connected();
    chat.conversation.running = true;
    answers.send(None).unwrap();
    sync(&mut chat);
    assert!(!chat.conversation.running);
    assert_eq!(chat.conversation.messages[0].role, Role::Error);
}

/// Con el puente y Claude de verdad (`cargo test -- --ignored`): gasta un poco de cupo.
#[test]
#[ignore = "necesita Node, las dependencias de bridge/ y Claude Code con sesión"]
fn the_real_bridge_asks_permission_and_resumes_the_session() {
    use std::time::{Duration, Instant};

    let project = std::env::temp_dir().join(format!("tutti-chat-{}", std::process::id()));
    std::fs::create_dir_all(&project).unwrap();
    let wake: Wake = std::sync::Arc::new(|| {});
    let wait = |chat: &mut Chat, until: &dyn Fn(&Chat) -> bool| {
        let started = Instant::now();
        while !until(chat) && started.elapsed() < Duration::from_secs(120) {
            chat.sync(Some(&project), &wake);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(until(chat), "{:?}", chat.conversation.messages);
    };
    let mut chat = Chat::default();
    chat.new_session(Agent::Claude);
    chat.sync(Some(&project), &wake);
    chat.mode = Mode::Manual;
    chat.send("Crea con la herramienta Write el archivo nota.txt con el texto hola.");
    wait(&mut chat, &|c| !c.conversation.permissions.is_empty());
    let id = chat.conversation.permissions[0].id.clone();
    chat.answer(&id, false, false);
    wait(&mut chat, &|c| !c.conversation.running);
    assert!(!project.join("nota.txt").exists());
    assert!(chat.conversation.messages.iter().any(|m| m.failed));

    let session = chat.conversation.session.clone().unwrap();
    chat.resume(Agent::Claude, &session, Path::new(""));
    wait(&mut chat, &|c| !c.conversation.messages.is_empty());
    assert_eq!(chat.conversation.messages[0].role, Role::User);
    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn each_conversation_keeps_receiving_its_own_events() {
    let (mut chat, _sent, answers) = connected();
    chat.run = 1;
    chat.conversation.running = true;
    chat.conversation.add(Role::User, "uno");
    let first = chat.id;
    chat.new_session(Agent::Codex);
    assert_ne!(chat.id, first);
    let event = json!({ "event": { "run": 1, "kind": "error", "message": "x" } });
    answers.send(Some(event)).unwrap();
    sync(&mut chat);
    assert!(chat.conversation.messages.is_empty());
    chat.switch(first);
    assert_eq!(chat.conversation.messages.len(), 2);
    assert!(chat.conversation.running);
}

#[test]
fn a_blank_conversation_left_behind_is_reused() {
    let mut chat = Chat::default();
    chat.conversation.add(Role::User, "uno");
    let first = chat.id;
    chat.new_session(Agent::Claude);
    let blank = chat.id;
    chat.switch(first);
    chat.new_session(Agent::Codex);
    assert_eq!(chat.id, blank);
    assert_eq!(chat.tabs().len(), 2);
    assert_eq!(chat.conversation.agent, Agent::Codex);
}

#[test]
fn a_blank_conversation_is_reused() {
    let mut chat = Chat::default();
    chat.new_session(Agent::Copilot);
    assert_eq!(chat.tabs().len(), 1);
    assert_eq!(chat.conversation.agent, Agent::Copilot);
}

#[test]
fn closing_keeps_the_front_conversation_and_always_leaves_one() {
    let mut chat = Chat::default();
    chat.conversation.add(Role::User, "uno");
    let first = chat.id;
    chat.new_session(Agent::Codex);
    let second = chat.id;
    chat.close(first);
    assert_eq!(chat.id, second);
    chat.close(second);
    assert_eq!(chat.tabs().len(), 1);
    assert!(chat.blank());
}

#[test]
fn only_a_btw_command_is_a_side_question() {
    assert_eq!(aside_question("/btw"), Some(""));
    assert_eq!(aside_question(" /BTW  qué hora es "), Some("qué hora es"));
    assert_eq!(aside_question("/btwx hola"), None);
    assert_eq!(aside_question("hola /btw"), None);
    assert_eq!(aside_question("/añ"), None);
}

#[test]
fn side_questions_stay_out_of_the_conversation() {
    let (mut chat, sent, answers) = connected();
    // «/btw» solo existe con Claude.
    chat.new_session(Agent::Claude);
    chat.conversation.running = true;
    chat.ask_aside("primera");
    chat.ask_aside("segunda");

    let methods: Vec<Value> = sent.try_iter().map(|m| m["method"].clone()).collect();
    assert_eq!(methods, ["chatBtw", "chatBtwCancel", "chatBtw"]);
    assert!(chat.conversation.messages.is_empty());
    assert!(chat.asides[0].done);

    let id = chat.asides[1].id;
    for event in [
        json!({ "kind": "btw", "btw": id, "text": "ho" }),
        json!({ "kind": "btw", "btw": id, "text": "la" }),
        json!({ "kind": "btw", "btw": id, "done": true }),
    ] {
        answers.send(Some(json!({ "event": event }))).unwrap();
    }
    sync(&mut chat);
    assert_eq!(chat.asides[1].answer, "hola");
    assert!(chat.asides[1].done);
    assert!(chat.conversation.running);

    chat.clear_asides();
    assert!(chat.asides.is_empty());
}

#[test]
fn mcp_request_asks_the_bridge_and_keeps_the_servers() {
    let (mut chat, sent, answers) = connected();
    chat.mcp_request("restart", Some("x"));
    assert!(chat.mcp_busy());
    let request = sent.try_recv().unwrap();
    assert_eq!(request["method"], "chatMcp");
    assert_eq!(request["params"]["project"], "/p");
    assert_eq!(request["params"]["action"], "restart");
    assert_eq!(request["params"]["server"], "x");
    let id = request["id"].clone();
    answers
        .send(Some(json!({ "id": id, "result": { "servers": [
            { "name": "g", "status": "connected", "error": "", "scope": "global" },
            { "name": "x", "status": "failed", "error": "no está en PATH", "scope": "project" },
        ] } })))
        .unwrap();
    sync(&mut chat);
    assert!(!chat.mcp_busy());
    let servers = chat.mcp_servers();
    assert_eq!(servers.len(), 2);
    // Primero los de esta carpeta, luego los globales.
    assert_eq!(
        (servers[0].name.as_str(), servers[0].status.as_str()),
        ("x", "failed")
    );
    assert_eq!(servers[0].error, "no está en PATH");
    assert_eq!(servers[1].scope, "global");
}
