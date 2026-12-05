use super::*;

#[test]
fn reads_the_portal_replies() {
    assert_eq!(parse_scheme("(<<uint32 1>>,)\n"), Some(false));
    assert_eq!(parse_scheme("(<<uint32 2>>,)\n"), Some(true));
    assert_eq!(parse_scheme("(<<uint32 0>>,)\n"), None);
    assert_eq!(
        parse_accent("(<<(0.0, 0.5, 1.0)>>,)\n"),
        Some([0, 128, 255])
    );
    // Sin color, el portal contesta valores fuera de rango.
    assert_eq!(parse_accent("(<<(-1.0, -1.0, -1.0)>>,)\n"), None);
}
