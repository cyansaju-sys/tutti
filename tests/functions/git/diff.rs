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

#[test]
fn hunks_follow_the_runs_of_changes() {
    let before = "1\n2\n3\n4\n5\n6\n7\n8\n";
    let after = "1\ndos\n3\n4\n5\n6\n7\n8\nnueve\n";
    let found = hunks(before, after);
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0],
        Hunk {
            old_start: 1,
            old_len: 1,
            new_start: 1,
            new_len: 1
        }
    );
    assert_eq!(found[1].old_len, 0);
    assert_eq!(found[1].new_start, 8);
}

#[test]
fn patch_has_no_context_and_marks_missing_newline() {
    let found = hunks("a\nb", "a\nc");
    let text = patch("x.txt", "a\nb", "a\nc", found[0]);
    assert_eq!(
        text,
        "--- a/x.txt\n+++ b/x.txt\n@@ -2,1 +2,1 @@\n-b\n\\ No newline at end of file\n+c\n\\ No newline at end of file\n"
    );
    let insert = patch("x", "a\n", "a\nb\n", hunks("a\n", "a\nb\n")[0]);
    assert!(insert.contains("@@ -1,0 +2,1 @@"));
}
