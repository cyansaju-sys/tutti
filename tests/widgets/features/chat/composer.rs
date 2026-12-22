use super::*;

#[test]
fn each_trigger_opens_its_list() {
    assert_eq!(query("/co"), Some(("", Query::Slash("co"))));
    // «/mcp» es un comando, no una lista de menciones.
    assert_eq!(query("/mcp:gi"), None);
    assert_eq!(
        query("/skill:gi"),
        Some(("", Query::Group(Group::Skills, "gi")))
    );
    assert_eq!(query("mira #sp"), Some(("mira ", Query::Hash("sp"))));
    assert_eq!(
        query("mira #spec:log"),
        Some(("mira ", Query::Group(Group::Specs, "log")))
    );
    assert_eq!(
        query("lee\n@src/ma"),
        Some(("lee\n", Query::Group(Group::File, "src/ma")))
    );
    // «/» solo vale al principio, y una mención terminada ya no abre nada.
    assert_eq!(query("ve a /tmp"), None);
    assert_eq!(query("#spec:login "), None);
}

#[test]
fn choosing_a_group_keeps_what_was_written_before() {
    let rows = openers(&HASH, "ch", "mira ", '#');
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].result, "mira #changes:");
}

#[test]
fn the_effort_bar_picks_the_nearest_level() {
    assert_eq!(level(-50.0, 0.0, 100.0, 5), 0);
    assert_eq!(level(40.0, 0.0, 100.0, 5), 2);
    assert_eq!(level(500.0, 0.0, 100.0, 5), 4);
    assert_eq!(level(50.0, 0.0, 100.0, 1), 0);
}

#[test]
fn effort_names_are_capitalized() {
    assert_eq!(effort_label("medium"), "Medium");
    assert_eq!(effort_label("xhigh"), "XHigh");
}

#[test]
fn hash_lists_every_group_and_slash_only_those_with_something() {
    let dir = std::env::temp_dir().join(format!("tutti-groups-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(".tutti/specs/login")).unwrap();
    let all = [Group::Specs, Group::Powers, Group::Hooks];
    let hash = available(&dir, &mut List::default(), '#', &all);
    assert_eq!(hash, all);
    let slash = available(&dir, &mut List::default(), '/', &all);
    assert!(slash.contains(&Group::Specs));
    assert!(!slash.contains(&Group::Hooks));
    let _ = std::fs::remove_dir_all(dir);
}
