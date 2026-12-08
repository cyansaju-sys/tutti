use serde_json::json;

use super::*;

fn talk() -> Conversation {
    let mut conversation = Conversation::new(Agent::Claude);
    conversation.running = true;
    conversation
}

#[test]
fn streamed_blocks_end_up_as_one_message() {
    let mut talk = talk();
    talk.apply(&json!({ "kind": "blockstart" }));
    talk.apply(&json!({ "kind": "delta", "text": "ho" }));
    talk.apply(&json!({ "kind": "delta", "text": "la" }));
    assert_eq!(talk.messages[0].text, "hola");
    talk.apply(&json!({ "kind": "text", "text": "hola." }));
    assert_eq!(talk.messages.len(), 1);
    assert_eq!(talk.messages[0].text, "hola.");
    assert!(!talk.messages[0].live);
}

#[test]
fn tools_keep_their_result_and_subagent_progress() {
    let mut talk = talk();
    talk.apply(&json!({ "kind": "tool", "id": "a", "name": "Agent", "sub": "revisor" }));
    talk.apply(&json!({ "kind": "tool", "id": "b", "name": "Read", "parent": "a" }));
    talk.apply(&json!({ "kind": "task", "id": "a", "status": "running", "tools": 3 }));
    talk.apply(&json!({ "kind": "toolResult", "id": "b", "text": "no existe", "error": true }));
    assert_eq!(talk.messages[0].task.as_ref().unwrap().tools, 3);
    assert_eq!(talk.messages[1].parent.as_deref(), Some("a"));
    assert!(talk.messages[1].failed);

    talk.apply(&json!({ "kind": "done" }));
    assert_eq!(talk.messages[0].task.as_ref().unwrap().status, "stopped");
}

#[test]
fn done_drops_pending_requests_and_empty_blocks() {
    let mut talk = talk();
    talk.apply(&json!({ "kind": "permission", "id": "1", "tool": "Bash", "input": "ls" }));
    talk.apply(&json!({ "kind": "question", "id": "2", "questions": [
        { "question": "¿Cuál?", "header": "Uno", "multiSelect": true, "options": [{ "label": "a" }] }
    ]}));
    talk.apply(&json!({ "kind": "blockstart", "think": true }));
    assert!(talk.asks[0].questions[0].multi);
    talk.apply(&json!({ "kind": "usage", "cost": 0.5, "input": 2 }));
    talk.apply(&json!({ "kind": "done" }));
    assert!(!talk.running);
    assert!(talk.permissions.is_empty() && talk.asks.is_empty() && talk.messages.is_empty());
    assert_eq!((talk.spent.cost, talk.spent.input), (0.5, 2));
}

#[test]
fn modes_cycle_from_the_default_one() {
    assert_eq!(Mode::default(), Mode::Auto);
    assert_eq!(Mode::Auto.next(), Mode::Manual);
    assert_eq!(Mode::Manual.next(), Mode::Edit);
}

#[test]
fn keeps_the_suggested_next_message_after_the_turn() {
    let mut conversation = talk();
    conversation.apply(&json!({ "kind": "suggestion", "text": "pasa las pruebas" }));
    conversation.apply(&json!({ "kind": "done" }));
    assert_eq!(conversation.suggestion.as_deref(), Some("pasa las pruebas"));
}

#[test]
fn a_key_question_is_secret() {
    let mut conversation = talk();
    conversation.apply(&json!({
        "kind": "question",
        "id": "1",
        "questions": [{ "question": "clave", "options": [], "secret": true }],
    }));
    assert!(conversation.asks[0].questions[0].secret);
}
