use super::*;

#[test]
fn fuzzy_matching_keeps_the_order() {
    assert!(matches("src/widgets/Menu/mod.rs", "wmen"));
    assert!(matches("Claude", "cae"));
    assert!(!matches("src/app.rs", "ppa"));
}
