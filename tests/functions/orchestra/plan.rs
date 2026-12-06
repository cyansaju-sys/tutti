use super::*;

fn role(name: &str, depends: &str) -> Role {
    parse_role(name, &format!("---\ndepends-on: {depends}\n---\n"))
}

#[test]
fn parses_a_role_file() {
    let text = "---\ndifficulty: high\ndepends-on: api, api, ui\nagent: claude\n---\n# Front\n\n## A\nWeb\n## B\nViews\n## C\nCareful\n";
    let role = parse_role("ui", text);
    assert_eq!(role.title, "Front");
    assert_eq!(role.depends_on, ["api"]);
    assert_eq!(role.level(), Difficulty::Hard);
    assert_eq!(
        (role.agent.as_str(), role.specialty.as_str()),
        ("claude", "Web")
    );
    assert_eq!(
        (role.deliverable.as_str(), role.description.as_str()),
        ("Views", "Careful")
    );
}

#[test]
fn launches_by_dependencies_and_skips_after_a_failure() {
    let roles = [role("api", ""), role("ui", "api"), role("docs", "ui")];
    let tasks: Vec<(String, String)> = ["docs", "ui", "api"]
        .map(|r| (r.to_owned(), "x".to_owned()))
        .into();
    let mut plan = build(1, "a1", &roles, &tasks).unwrap();
    assert_eq!(plan.launch_order(), ["api", "ui", "docs"]);
    assert_eq!(plan.ready(), [2]);
    plan.items[2].state = State::Failed;
    assert_eq!(plan.blocked_by_failure(), [1]);
    assert!(!plan.finished());
}

#[test]
fn rejects_cycles_repeats_and_unknown_roles() {
    let roles = [role("a", "b"), role("b", "a")];
    let tasks = |names: &[&str]| -> Vec<(String, String)> {
        names
            .iter()
            .map(|r| ((*r).to_owned(), "x".to_owned()))
            .collect()
    };
    assert!(
        build(1, "a1", &roles, &tasks(&["a", "b"]))
            .unwrap_err()
            .contains("ciclo")
    );
    assert!(build(1, "a1", &roles, &tasks(&["a", "a"])).is_err());
    assert!(build(1, "a1", &roles, &tasks(&["z"])).is_err());
}
