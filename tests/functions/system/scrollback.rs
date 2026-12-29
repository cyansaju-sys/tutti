use std::num::NonZeroU16;

use super::*;

fn parser(rows: u16, cols: u16) -> vt100::Parser {
    let size = |n| NonZeroU16::new(n).unwrap();
    vt100::Parser::new(size(rows), size(cols), 5000)
}

#[test]
fn saved_terminals_survive_a_round_trip_and_garbage_is_empty() {
    let saved = Saved {
        terminals: vec![Shell {
            cwd: Some("/p".into()),
            history: "\x1b[mhola".into(),
        }],
        active: 0,
        open: true,
    };
    assert_eq!(parse(&text(&saved)), saved);
    assert_eq!(parse("nada"), Saved::default());
}

#[test]
fn the_captured_history_draws_the_same_again() {
    let mut old = parser(3, 10);
    old.process(b"uno\r\n\x1b[31mrojo\x1b[m\r\n  sangrado\r\nabcdefghijKLM\r\nfin\r\n\r\n");
    let history = capture(old.screen_mut());

    let mut new = parser(20, 10);
    new.process(history.as_bytes());
    let rows: Vec<String> = new.screen().rows(0, 10).collect();
    assert_eq!(
        &rows[..7],
        ["uno", "rojo", "  sangrado", "abcdefghij", "KLM", "fin", ""]
    );
    assert_eq!(
        new.screen().cell(1, 0).unwrap().fgcolor(),
        vt100::Color::Idx(1)
    );
    // La línea partida sigue siendo una sola.
    assert!(new.screen().row_wrapped(3));
}

#[test]
fn only_the_last_lines_are_kept() {
    let mut old = parser(5, 20);
    for n in 0..MAX_LINES + 20 {
        old.process(format!("{n}\r\n").as_bytes());
    }
    let history = capture(old.screen_mut());
    assert_eq!(history.split("\r\n").count(), MAX_LINES);
    assert!(history.starts_with("\x1b[m20\r\n"));
    // Capturar no mueve lo que se está viendo.
    assert_eq!(old.screen().scrollback(), 0);
}
