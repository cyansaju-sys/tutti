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
