use super::*;

#[test]
fn each_cli_resumes_in_its_own_way() {
    let data = json!({ "command": "codex", "id": "abc", "title": "", "end": 5 });
    let session = parse(&data).unwrap();
    assert_eq!(session.resume_args(), ["resume", "abc"]);
    assert_eq!(session.key(), "codex:abc");
    assert!(!session.title.is_empty());
    assert!(parse(&json!({ "command": "claude", "id": "--yolo" })).is_none());
}

#[test]
fn opencode_sessions_are_listed_and_resumed_by_id() {
    let data = json!({ "command": "opencode", "id": "ses_1", "title": "Algo", "end": 9 });
    let session = parse(&data).unwrap();
    assert_eq!(session.agent(), "OpenCode");
    assert_eq!(session.resume_args(), ["--session", "ses_1"]);
    assert_eq!(session.key(), "opencode:ses_1");
}

#[test]
fn age_is_short() {
    assert_eq!(ago(0, 45 * 60_000), "45m");
    assert_eq!(ago(0, 23 * 3_600_000), "23h");
    assert_eq!(ago(0, 96 * 3_600_000), "4d");
}
