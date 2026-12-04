use std::num::NonZeroU16;

use super::*;

/// Una sesión sin proceso, que descarta lo que se le escribe.
pub fn fake(rows: u16) -> Session {
    let parser = vt100::Parser::new(
        NonZeroU16::new(rows).unwrap(),
        NonZeroU16::new(40).unwrap(),
        100,
    );
    Session::new(parser, Box::new(std::io::sink()))
}

#[test]
fn reads_history_and_screen_without_moving_the_view() {
    let session = fake(4);
    for n in 1..=11 {
        session.received(format!("line {n}\r\n").as_bytes());
    }
    let all: Vec<String> = (1..=11).map(|n| format!("line {n}")).collect();
    session
        .parser
        .lock()
        .unwrap()
        .screen_mut()
        .set_scrollback(2);
    assert_eq!(session.screen_text(100), all.join("\n"));
    assert_eq!(session.screen_text(2), "line 10\nline 11");
    assert_eq!(session.parser.lock().unwrap().screen().scrollback(), 2);
}

#[test]
fn pasting_is_not_submitting() {
    let session = fake(4);
    assert!(session.typed_seconds() > 900.0);
    let before = Instant::now();
    session.type_bytes(b"\x1b[200~a\rb\x1b[201~");
    assert!(session.typed_seconds() < 1.0);
    assert!(!session.submitted_after(before));
    session.type_bytes(b"\r");
    assert!(session.submitted_after(before));
}
