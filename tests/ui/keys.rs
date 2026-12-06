use super::*;

#[test]
fn every_factory_combo_can_be_typed() {
    for command in &keybindings::COMMANDS {
        let mut modifiers = Modifiers::NONE;
        let mut parts: Vec<&str> = command.combo.split('+').collect();
        let key = Key::from_name(parts.pop().unwrap()).unwrap();
        modifiers.ctrl = parts.contains(&"Ctrl");
        modifiers.shift = parts.contains(&"Shift");
        modifiers.alt = parts.contains(&"Alt");
        assert_eq!(combo_of(key, modifiers), command.combo);
    }
}
