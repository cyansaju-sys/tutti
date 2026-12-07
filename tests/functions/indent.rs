use super::*;

/// Pulsa Enter donde está `|` y devuelve el texto con el cursor marcado igual.
fn enter(marked: &str, colon: bool) -> String {
    let at = marked.find('|').unwrap();
    let mut text = marked.replacen('|', "", 1);
    let change = newline(&text, at..at, "  ", colon);
    text.replace_range(change.range, &change.insert);
    text.insert(change.cursor, '|');
    text
}

#[test]
fn keeps_the_indent_of_the_line() {
    assert_eq!(enter("{\n  \"a\": 1,|\n}", false), "{\n  \"a\": 1,\n  |\n}");
    assert_eq!(enter("\tx|", false), "\tx\n\t|");
    assert_eq!(enter("x|", false), "x\n|");
}

#[test]
fn adds_a_level_after_opening_a_block() {
    assert_eq!(enter("  a: {|", false), "  a: {\n    |");
    assert_eq!(enter("  a: [|]", false), "  a: [\n    |\n  ]");
    assert_eq!(enter("if x:|", true), "if x:\n  |");
    assert_eq!(enter("case x:|", false), "case x:\n|");
}

#[test]
fn does_not_stack_spaces() {
    assert_eq!(enter("  a|   b", false), "  a\n  |b");
    assert_eq!(enter(" |   a", false), " \n |a");
}
