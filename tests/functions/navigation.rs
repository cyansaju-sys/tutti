use super::*;

fn visited(names: &[&str]) -> History {
    let mut history = History::default();
    for name in names {
        history.visit(Path::new(name));
    }
    history
}

#[test]
fn goes_back_and_forward() {
    let mut history = visited(&["a", "b", "b", "c"]);
    assert_eq!(history.go_back(|_| true), Some("b".into()));
    assert_eq!(history.go_back(|_| true), Some("a".into()));
    assert!(!history.can_go_back());
    assert_eq!(history.go_forward(|_| true), Some("b".into()));
    // Ir a otro sitio corta el camino de delante.
    history.visit(Path::new("d"));
    assert!(!history.can_go_forward());
}

#[test]
fn skips_what_no_longer_exists() {
    let mut history = visited(&["a", "borrado", "c"]);
    let exists = |file: &Path| file != Path::new("borrado");
    assert_eq!(history.go_back(exists), Some("a".into()));
    assert_eq!(history.go_forward(exists), Some("c".into()));
}
