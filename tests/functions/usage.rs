use super::*;

#[test]
fn expired_and_unknown_limits_are_dropped() {
    let data = json!({
        "limits": [
            { "key": "five_hour", "percent": 32, "resetsAt": 200 },
            { "key": "seven_day", "percent": 5, "resetsAt": 50 },
            { "key": "nuevo", "percent": 1, "resetsAt": 200 },
            { "minutes": 43200, "percent": 21.5, "resetsAt": 300 }
        ],
        "window": { "tokens": 1500, "end": 400 },
        "error": ""
    });
    let usage = parse("Claude Code", "claude", &data, 100);
    let labels: Vec<&str> = usage.limits.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(labels, [t("m.us.five"), "30 días"]);
    assert_eq!(usage.window, Some((1500, 400)));
    assert!(usage.note.is_empty());
}

#[test]
fn amounts_are_short() {
    assert_eq!(tokens(850), "850");
    assert_eq!(tokens(47_649), "47.6 k");
    assert_eq!(delta(125 * 60_000), "2 h 05 min");
    assert_eq!(delta(3 * 24 * 3_600_000), "3 d");
}
