use super::*;

#[test]
fn finds_and_resolves() {
    let text = "a\n<<<<<<< HEAD\nmío\n||||||| base\nviejo\n=======\nsuyo\n>>>>>>> rama\nz";
    let found = find(text);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].incoming_label, "rama");
    assert_eq!(resolve(text, &found[0], Choice::Current), "a\nmío\nz");
    assert_eq!(resolve(text, &found[0], Choice::Both), "a\nmío\nsuyo\nz");
    assert!(find("<<<<<<< sin cierre\n").is_empty());
}
