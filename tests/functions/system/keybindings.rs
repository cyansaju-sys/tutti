use super::*;

#[test]
fn factory_combos_are_unique_and_assignable() {
    let none = Overrides::new();
    for c in &COMMANDS {
        assert!(assignable(c.combo), "{}", c.combo);
        assert_eq!(conflict(c.combo, c.id, &none), None, "{}", c.combo);
    }
}

#[test]
fn a_change_frees_the_old_combo_and_takes_the_new_one() {
    let changed = Overrides::from([("save".to_owned(), "Alt+S".to_owned())]);
    assert_eq!(binding("save", &changed), "Alt+S");
    assert_eq!(conflict("Ctrl+S", "goLine", &changed), None);
    assert_eq!(
        conflict("Alt+S", "goLine", &changed),
        Some(Conflict::Taken("sc.save"))
    );
    assert_eq!(
        conflict("Ctrl+C", "goLine", &changed),
        Some(Conflict::Reserved)
    );
    assert!(assignable("F5"));
    assert!(!assignable("Shift+A"));
    assert!(!assignable("F"));
    assert_eq!(shown("Ctrl+Shift+P"), "Ctrl + Shift + P");
}
