use super::*;

fn history() -> Vec<String> {
    sent(["uno", " dos ", "dos", "", "tres"].into_iter())
}

#[test]
fn only_what_was_sent_is_kept_without_repeats() {
    assert_eq!(history(), ["uno", "dos", "tres"]);
}

#[test]
fn up_walks_back_and_down_returns_to_the_draft() {
    let (history, mut recall) = (history(), Recall::default());
    assert_eq!(recall.older("borrador", &history).as_deref(), Some("tres"));
    assert_eq!(recall.older("tres", &history).as_deref(), Some("dos"));
    assert_eq!(recall.older("dos", &history).as_deref(), Some("uno"));
    assert_eq!(recall.older("uno", &history), None);
    assert_eq!(recall.newer(&history).as_deref(), Some("dos"));
    assert_eq!(recall.newer(&history).as_deref(), Some("tres"));
    assert_eq!(recall.newer(&history).as_deref(), Some("borrador"));
    assert!(!recall.browsing());
    assert_eq!(recall.newer(&history), None);
}

#[test]
fn editing_what_was_recalled_stops_the_walk() {
    let (history, mut recall) = (history(), Recall::default());
    recall.older("", &history);
    recall.typed("tres");
    assert!(recall.browsing());
    recall.typed("tres y más");
    assert!(!recall.browsing());
}

#[test]
fn an_empty_history_gives_nothing() {
    let mut recall = Recall::default();
    assert_eq!(recall.older("x", &[]), None);
    assert!(!recall.browsing());
}
