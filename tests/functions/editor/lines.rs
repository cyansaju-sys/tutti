use super::*;

/// Aplica el cambio y marca la selección con `[` y `]` (o `|` si es un cursor).
fn run(marked: &str, act: impl Fn(&str, &Range<usize>) -> Option<Edit>) -> Option<String> {
    let (text, sel) = parse(marked);
    let edit = act(&text, &sel)?;
    let mut out = text;
    out.replace_range(edit.range, &edit.insert);
    Some(show(&out, &edit.select))
}

fn parse(marked: &str) -> (String, Range<usize>) {
    if let Some(at) = marked.find('|') {
        return (marked.replacen('|', "", 1), at..at);
    }
    let from = marked.find('[').unwrap();
    let to = marked.find(']').unwrap() - 1;
    (marked.replace(['[', ']'], ""), from..to)
}

fn show(text: &str, sel: &Range<usize>) -> String {
    let mut out = text.to_owned();
    if sel.start == sel.end {
        out.insert(sel.start, '|');
    } else {
        out.insert(sel.end, ']');
        out.insert(sel.start, '[');
    }
    out
}

#[test]
fn tab_indents_every_touched_line_and_shift_tab_undoes_it() {
    assert_eq!(
        run("a\n[b\nc]\nd", |t, s| indent(t, s, "  ", true)).unwrap(),
        "a\n  [b\n  c]\nd"
    );
    assert_eq!(run("x|", |t, s| indent(t, s, "  ", true)).unwrap(), "  x|");
    assert_eq!(
        run("  [a\n    b]", |t, s| indent(t, s, "  ", false)).unwrap(),
        "[a\n  b]"
    );
    assert!(run("a|", |t, s| indent(t, s, "  ", false)).is_none());
}

#[test]
fn lines_move_up_and_down_with_the_selection() {
    assert_eq!(
        run("a\nb|\nc", |t, s| move_lines(t, s, true)).unwrap(),
        "b|\na\nc"
    );
    assert_eq!(
        run("a\n|b\nc", |t, s| move_lines(t, s, false)).unwrap(),
        "a\nc\n|b"
    );
    assert!(run("|a\nb", |t, s| move_lines(t, s, true)).is_none());
    assert!(run("a\n|b", |t, s| move_lines(t, s, false)).is_none());
}

#[test]
fn lines_are_copied_and_deleted() {
    assert_eq!(
        run("a\nb|\nc", |t, s| copy_lines(t, s, false)).unwrap(),
        "a\nb\nb|\nc"
    );
    assert_eq!(
        run("a\nb|\nc", |t, s| copy_lines(t, s, true)).unwrap(),
        "a\nb|\nb\nc"
    );
    assert_eq!(run("a\nb|\nc", delete_lines).unwrap(), "a\n|c");
    assert_eq!(run("a\nb|", delete_lines).unwrap(), "a|");
}

#[test]
fn a_blank_line_opens_with_the_same_indent() {
    let (text, sel) = parse("  if x {|\n  }");
    let below = open_line(&text, &sel, true);
    assert_eq!(below.insert, "\n  ");
    let (text, sel) = parse("  fo|o");
    let above = open_line(&text, &sel, false);
    assert_eq!((above.insert.as_str(), above.select), ("  \n", 2..2));
}

#[test]
fn comments_toggle_on_all_touched_lines() {
    let toggle = |t: &str, s: &Range<usize>| toggle_comment(t, s, "//");
    assert_eq!(run("  [a\n\n  b]", toggle).unwrap(), "  // [a\n\n  // b]");
    assert_eq!(run("// [a\n// b]", toggle).unwrap(), "[a\nb]");
    // Si falta alguna, se comentan todas.
    assert_eq!(run("[// a\nb]", toggle).unwrap(), "// [// a\n// b]");
    assert_eq!(comment_prefix("py"), Some("#"));
    assert_eq!(comment_prefix("md"), None);
}

#[test]
fn brackets_and_quotes_close_skip_and_wrap() {
    let typed = |marked: &str, c: char| run(marked, |t, s| type_pair(t, s, c));
    assert_eq!(typed("|", '(').unwrap(), "(|)");
    assert_eq!(typed("f|\n", '{').unwrap(), "f{|}\n");
    assert_eq!(typed("(|)", ')').unwrap(), "()|");
    assert!(typed("a[b]c", '(').is_some());
    assert!(typed("|x", '(').is_none());
    assert_eq!(typed("[hola]", '"').unwrap(), "\"[hola]\"");
    // Un apóstrofo tras una letra es texto, no comillas.
    assert!(typed("don|", '\'').is_none());
}

#[test]
fn backspace_removes_an_empty_pair() {
    assert_eq!(run("(|)", backspace_pair).unwrap(), "|");
    assert_eq!(run("\"|\"", backspace_pair).unwrap(), "|");
    assert!(run("(a|)", backspace_pair).is_none());
}

#[test]
fn a_bracket_finds_its_pair() {
    let text = "f(a, [b], {c})";
    assert_eq!(matching_bracket(text, 2), Some((1, 13)));
    assert_eq!(matching_bracket(text, 14), Some((13, 1)));
    assert_eq!(matching_bracket(text, 6), Some((5, 7)));
    assert_eq!(matching_bracket("(a", 1), None);
}
