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

#[test]
fn the_chat_column_lists_pinned_sessions_first() {
    let list: Vec<Session> = ["a", "b", "c", "d"]
        .iter()
        .filter_map(|id| parse(&json!({ "command": "claude", "id": id, "title": id })))
        .collect();
    let marks = Marks {
        pinned: vec!["claude:c".into()],
        done: vec!["claude:d".into()],
        ..Marks::default()
    };
    let ids = |found: Vec<&Session>| found.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
    let open = ["a".to_owned()];
    assert_eq!(ids(marks.select(&list, &open, "", false)), ["c", "b"]);
    assert_eq!(ids(marks.select(&list, &open, "B", false)), ["b"]);
    assert_eq!(ids(marks.select(&list, &open, "", true)), ["d"]);
}

#[test]
fn the_other_agents_resume_from_their_cli_and_databases_are_not_deleted() {
    let session = |command: &str| parse(&json!({ "command": command, "id": "x1" })).unwrap();
    assert_eq!(session("agy").resume_args(), ["--conversation", "x1"]);
    assert_eq!(session("copilot").resume_args(), ["--resume=x1"]);
    assert_eq!(
        session("kiro-cli").resume_args(),
        ["chat", "--resume-id", "x1"]
    );
    assert!(!session("agy").deletable() && !session("copilot").deletable());
    assert!(session("kiro-cli").deletable());
    assert!(!session("copilot").in_chat());
}
