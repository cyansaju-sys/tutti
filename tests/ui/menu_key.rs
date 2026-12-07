use super::*;

fn key(key: Key, pressed: bool, repeat: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn takes_only_the_menu_key() {
    let mut events = vec![key(Key::Menu, true, false), key(Key::A, true, false)];
    assert!(take(&mut events));
    assert_eq!(events, [key(Key::A, true, false)]);
}

#[test]
fn ignores_release_and_repeat() {
    let mut events = vec![key(Key::Menu, true, true), key(Key::Menu, false, false)];
    assert!(!take(&mut events));
    assert!(events.is_empty());
}
