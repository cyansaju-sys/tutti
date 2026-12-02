#![allow(dead_code)] // la paleta se irá usando según se añadan widgets

use eframe::egui::{self, Color32, CornerRadius, Stroke};

// Paleta oscura de la app anterior (legacy/src/styles/index.css).
pub const BG: Color32 = Color32::from_rgb(0x07, 0x08, 0x0c);
pub const BAR: Color32 = Color32::from_rgb(0x0a, 0x0c, 0x12);
/// Fondo de la terminal: un punto más azulado que el de la ventana.
pub const TERMINAL: Color32 = Color32::from_rgb(0x09, 0x0c, 0x14);
/// Cabecera del panel de terminal: un punto más clara que la terminal.
pub const TERMINAL_BAR: Color32 = Color32::from_rgb(0x0e, 0x12, 0x1c);
pub const SURFACE: Color32 = Color32::from_rgb(0x0d, 0x0f, 0x16);
pub const PANEL: Color32 = Color32::from_rgb(0x11, 0x14, 0x1d);
pub const POP: Color32 = Color32::from_rgb(0x0f, 0x12, 0x1a);
pub const LINE: Color32 = Color32::from_rgb(0x36, 0x3c, 0x4f);
pub const ACCENT: Color32 = Color32::from_rgb(0xa9, 0xc2, 0xe0);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(0x5f, 0x71, 0x89);
pub const MUTED: Color32 = Color32::from_rgb(0x7a, 0x80, 0x99);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xef);
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x22, 0x2c, 0x3c);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x6b, 0x81);

/// Velo translúcido blanco (`bg-ov/N` de la app anterior).
pub fn overlay(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

/// Fuentes de la terminal: DejaVu Sans Mono y los símbolos Nerd Font (iconos de prompts como powerlevel10k).
fn fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    defs.font_data.insert(
        "dejavu-mono".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/DejaVuSansMono.ttf"
        ))),
    );
    defs.font_data.insert(
        "nerd-symbols".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/SymbolsNerdFontMono-Regular.ttf"
        ))),
    );
    let mono = defs
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default();
    mono.insert(0, "dejavu-mono".into());
    mono.push("nerd-symbols".into());
    defs.families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("nerd-symbols".into());
    ctx.set_fonts(defs);
}

pub fn apply(ctx: &egui::Context) {
    fonts(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    // Menús flotantes como `Menu.tsx`: bg-pop/75, borde ov/8, rounded-md y sombra 0 6 18.
    v.window_fill = Color32::from_rgba_unmultiplied(0x0f, 0x12, 0x1a, 235);
    v.window_stroke = Stroke::new(1.0, overlay(20));
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(6);
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(100),
    };
    v.override_text_color = None;

    let radius = CornerRadius::same(4);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = radius;
        w.bg_stroke = Stroke::NONE;
    }
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, MUTED);
    v.widgets.hovered.weak_bg_fill = overlay(26);
    v.widgets.hovered.bg_fill = overlay(26);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.weak_bg_fill = overlay(38);
    v.widgets.active.bg_fill = overlay(38);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.open.weak_bg_fill = overlay(26);
    v.widgets.open.bg_fill = overlay(26);
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|style| style.spacing.menu_margin = egui::Margin::symmetric(3, 4));
}
