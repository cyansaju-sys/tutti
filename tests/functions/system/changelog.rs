use super::*;

const TEXT: &str =
    "# News\n\nIntro\n\n## Tutti Sax (1.6.0)\n\n- a\n\n## v1.5.1\n\n- b\n\n## 1.5.0\n\n- c\n";

fn versions(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.version.as_str()).collect()
}

#[test]
fn it_reads_versions_names_and_bodies() {
    let entries = parse(TEXT);
    assert_eq!(versions(&entries), ["1.6.0", "1.5.1", "1.5.0"]);
    assert_eq!(entries[0].name, "Tutti Sax");
    assert_eq!(entries[1].name, "");
    assert_eq!(entries[0].body.trim(), "- a");
}

#[test]
fn it_shows_what_was_skipped_or_the_current_version() {
    let since = shown(parse(TEXT), Some("1.5.0"), "1.6.0");
    assert_eq!(versions(&since), ["1.6.0", "1.5.1"]);
    assert_eq!(versions(&shown(parse(TEXT), None, "1.5.1")), ["1.5.1"]);
    // Al volver a una versión anterior no hay nada nuevo: se enseña la última.
    assert_eq!(
        versions(&shown(parse(TEXT), Some("2.0.0"), "1.6.0")),
        ["1.6.0"]
    );
}

#[test]
fn only_an_update_asks_for_the_news() {
    assert_eq!(updated_from(None, "1.6.0"), None);
    assert_eq!(updated_from(Some("1.6.0".into()), "1.6.0"), None);
    assert_eq!(
        updated_from(Some("1.5.12".into()), "1.6.0"),
        Some("1.5.12".into())
    );
}

#[test]
fn both_changelogs_describe_the_installed_version() {
    for english in [false, true] {
        let first = &entries(english)[0];
        assert_eq!(first.version, VERSION);
        assert!(!first.name.is_empty());
    }
}
