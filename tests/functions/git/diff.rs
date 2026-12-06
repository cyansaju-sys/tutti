use super::*;

#[test]
fn changes_are_paired_and_the_rest_folded() {
    let before = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
    let found = rows(before, "1\n2\n3\n4\n5\n6\n7\nocho\n9\nmás\n");
    assert_eq!(found[0], Row::Fold(4));
    assert!(found.contains(&Row::Change(
        Some((8, "8".into())),
        Some((8, "ocho".into()))
    )));
    assert_eq!(
        found.last(),
        Some(&Row::Change(None, Some((10, "más".into()))))
    );
    assert!(rows(before, before).is_empty());
    assert_eq!(rows("", "a").len(), 1);
}
