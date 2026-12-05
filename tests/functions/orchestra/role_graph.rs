use super::*;

fn role(name: &str, deps: &[&str]) -> Role {
    Role {
        name: name.into(),
        title: name.into(),
        depends_on: deps.iter().map(|d| (*d).to_owned()).collect(),
        ..Role::default()
    }
}

#[test]
fn a_role_sits_below_everything_it_depends_on() {
    let layout = layout(&[
        role("api", &[]),
        role("web", &["api"]),
        role("movil", &["api"]),
        role("qa", &["web", "fantasma"]),
    ]);
    let node = |id: &str| layout.nodes.iter().find(|n| n.id == id).unwrap();
    assert_eq!(
        (node("api").level, node("web").level, node("qa").level),
        (0, 1, 2)
    );
    assert!(node("fantasma").missing);
    assert_eq!(
        node("api").slot,
        (node("web").slot + node("movil").slot) / 2.0
    );
    assert_eq!(layout.rows, 3);
    assert!(!layout.cycles);
}

#[test]
fn a_cycle_is_reported_and_every_role_is_placed() {
    let layout = layout(&[role("a", &["b"]), role("b", &["a"])]);
    assert!(layout.cycles);
    assert_eq!(layout.nodes.len(), 2);
    assert!(layout.columns >= 1);
}
