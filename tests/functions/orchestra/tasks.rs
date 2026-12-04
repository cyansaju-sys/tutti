use std::path::PathBuf;

use super::*;

fn task(age: u64) -> Task {
    Task {
        id: 1,
        agent_id: "a2".into(),
        agent: "Codex".into(),
        command: "codex".into(),
        caller: "a1".into(),
        caller_name: "Claude Code".into(),
        cwd: PathBuf::new(),
        task: "do\nit".into(),
        model: None,
        difficulty: None,
        started: Instant::now()
            .checked_sub(Duration::from_secs(age))
            .unwrap(),
        ended: None,
        report: None,
        asking: None,
        notified: false,
        nudged: false,
        asked_input: false,
        slow_noted: false,
        scored: false,
    }
}

fn seen(idle: f64, connected: bool) -> Option<Seen> {
    Some(Seen {
        idle,
        awaiting_input: false,
        connected,
    })
}

#[test]
fn silence_ends_a_task_only_without_report_done() {
    assert_eq!(task(1).status(seen(100.0, false)), Status::Working);
    assert_eq!(task(60).status(seen(1.0, false)), Status::Working);
    assert_eq!(task(60).status(seen(10.0, false)), Status::Done);
    let mut connected = task(60);
    assert_eq!(connected.status(seen(50.0, true)), Status::Working);
    connected.nudged = true;
    assert_eq!(connected.status(seen(50.0, true)), Status::Done);
    assert_eq!(task(60).status(None), Status::Closed);
}

#[test]
fn the_note_says_how_to_follow_up() {
    let note = outcome_note(&task(60), Status::Done);
    assert!(note.contains("«do it»") && note.contains("read_agent_output"));
}
