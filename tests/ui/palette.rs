use super::*;

#[test]
fn oklch_round_trips() {
    let color = [0x3a, 0x78, 0xc0];
    let (chroma, hue) = chroma_hue(color);
    // La luz de ese color en OKLab.
    let back = from_oklch(0.564, chroma, hue);
    assert!(back.b() > back.g() && back.g() > back.r(), "{back:?}");
}

#[test]
fn a_blue_system_color_tints_editor_terminal_and_panels_alike() {
    let tinted = build(false, Some([0x35, 0x84, 0xe4]));
    let surface = tinted.surface;
    assert!(surface.b() > surface.r(), "{surface:?}");
    assert_eq!(tinted.terminal, surface);
    assert_eq!(tinted.terminal_bar, surface);
    assert_eq!(tinted.panel, surface);
    // El marco de la ventana, más oscuro.
    assert!(tinted.bg.b() < surface.b());
}

#[test]
fn the_system_color_tints_both_modes() {
    for light in [false, true] {
        let tinted = build(light, Some([0x20, 0xa0, 0x40]));
        assert!(tinted.accent.g() > tinted.accent.r(), "{:?}", tinted.accent);
        assert_eq!(tinted.danger, build(light, None).danger);
        // El texto sigue contrastando con el fondo.
        let sum = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
        assert!(sum(tinted.text).abs_diff(sum(tinted.surface)) > 350);
    }
}
