use super::*;

#[test]
fn searches_label_and_detail_keeping_the_order() {
    let item = |label, detail| Item {
        label,
        detail,
        section: "",
        right: "",
        tone: Tone::Muted,
        checked: false,
    };
    let items = [
        item("OpenAI", ""),
        item("Anthropic", ""),
        item("GPT", "openai"),
    ];
    assert_eq!(found(&items, " openai "), [0, 2]);
    assert_eq!(found(&items, ""), [0, 1, 2]);
    assert!(found(&items, "zzz").is_empty());
}
