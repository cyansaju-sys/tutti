use super::*;

fn candidate(id: Option<&str>, tier: Tier, busy: bool) -> Candidate {
    Candidate {
        id: id.map(str::to_owned),
        name: "Agent".into(),
        command: "agent".into(),
        tier,
        busy,
        history: json!({}),
    }
}

#[test]
fn recognizes_model_tiers() {
    assert_eq!(tier(Some("claude-opus-5-5")), (Tier::Advanced, true));
    assert_eq!(tier(Some("claude-haiku-5-5")), (Tier::Basic, true));
    assert_eq!(tier(Some("gpt-5-mini")), (Tier::Basic, true));
    assert_eq!(tier(Some("gemini")), (Tier::Standard, true));
    assert_eq!(tier(Some("other")), (Tier::Standard, false));
    assert_eq!(tier(None), (Tier::Standard, false));
}

#[test]
fn picks_the_cheapest_capable_and_free_agent() {
    let list = [
        candidate(Some("a2"), Tier::Advanced, false),
        candidate(Some("a3"), Tier::Basic, false),
        candidate(Some("a4"), Tier::Basic, true),
    ];
    let chosen = |d| pick(&list, d).0.and_then(|c| c.id.clone());
    assert_eq!(chosen(Difficulty::Easy).as_deref(), Some("a3"));
    assert_eq!(chosen(Difficulty::Hard).as_deref(), Some("a2"));
    // Si ninguno llega, el más capaz.
    let low = [candidate(None, Tier::Basic, false)];
    assert!(pick(&low, Difficulty::Hard).0.is_some());
    assert!(pick(&[], Difficulty::Easy).0.is_none());
}

#[test]
fn history_adds_up_and_penalizes() {
    let mut history = Value::Object(Map::new());
    for ok in [false, false, true] {
        let map = history.as_object().unwrap().clone();
        history = add_outcome(map, "a|", Difficulty::Easy, ok);
    }
    assert_eq!(history["a|"]["easy"], json!({ "ok": 1, "fail": 2 }));
    assert_eq!(history_penalty(&history["a|"], Difficulty::Easy), 27);
    assert_eq!(history_penalty(&history["a|"], Difficulty::Hard), 0);
}
