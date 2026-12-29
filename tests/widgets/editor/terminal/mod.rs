use super::*;

#[test]
fn the_wheel_is_reported_in_sgr_or_the_old_format() {
    let sgr = wheel(64, 9, 4, vt100::MouseProtocolEncoding::Sgr);
    assert_eq!(sgr, b"\x1b[<64;10;5M");
    let old = wheel(65, 0, 0, vt100::MouseProtocolEncoding::Default);
    assert_eq!(old, [0x1b, b'[', b'M', 32 + 65, 33, 33]);
    // Más allá de la columna 223 el formato antiguo se queda en el último byte.
    let far = wheel(64, 900, 0, vt100::MouseProtocolEncoding::Default);
    assert_eq!(far[4], 255);
}

#[test]
fn clicks_say_which_button_and_cell() {
    let sgr = vt100::MouseProtocolEncoding::Sgr;
    assert_eq!(mouse_report(0, 2, 0, sgr, false), b"\x1b[<0;3;1M");
    assert_eq!(mouse_report(2, 2, 0, sgr, true), b"\x1b[<2;3;1m");
    let old = vt100::MouseProtocolEncoding::Default;
    assert_eq!(mouse_report(0, 0, 0, old, true)[3], 32 + 3);
    assert_eq!(held_keys(Modifiers::CTRL), 16);
}

#[test]
fn modified_keys_are_told_apart() {
    let keys = |key, m| key_bytes(key, m, false).unwrap();
    assert_eq!(keys(Key::ArrowLeft, Modifiers::CTRL), b"\x1b[1;5D");
    assert_eq!(keys(Key::ArrowLeft, Modifiers::NONE), b"\x1b[D");
    assert_eq!(keys(Key::Delete, Modifiers::SHIFT), b"\x1b[3;2~");
    assert_eq!(keys(Key::P, Modifiers::ALT), b"\x1bp");
    assert_eq!(keys(Key::P, Modifiers::CTRL), [16]);
    assert_eq!(keys(Key::Enter, Modifiers::ALT), b"\x1b\r");
}
