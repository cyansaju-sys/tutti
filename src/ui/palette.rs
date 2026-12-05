//! Los colores de la app: gris grafito con acento cobre, en oscuro y claro y, si se pide, teñidos
//! con el color de acento del sistema.

use std::sync::RwLock;

use eframe::egui::Color32;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub light: bool,
    pub bg: Color32,
    pub bar: Color32,
    pub terminal: Color32,
    pub terminal_bar: Color32,
    pub surface: Color32,
    pub panel: Color32,
    pub pop: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub muted: Color32,
    pub text: Color32,
    pub accent_bg: Color32,
    pub accent_bg_dark: Color32,
    pub selection: Color32,
    pub danger: Color32,
    pub ok: Color32,
    pub git_modified: Color32,
    pub git_added: Color32,
    pub git_deleted: Color32,
    pub git_conflict: Color32,
    pub git_staged: Color32,
    pub warning: Color32,
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const DARK: Palette = Palette {
    light: false,
    bg: hex(0x17191c),
    bar: hex(0x1d2023),
    terminal: hex(0x222429),
    terminal_bar: hex(0x222429),
    surface: hex(0x222429),
    panel: hex(0x222429),
    pop: hex(0x282b31),
    line: hex(0x3a3e47),
    accent: hex(0xe6a57e),
    accent_dim: hex(0x8a6a57),
    muted: hex(0x8a8f9a),
    text: hex(0xe6e8ec),
    accent_bg: hex(0x3a2b22),
    accent_bg_dark: hex(0x2f231c),
    selection: hex(0x4a362a),
    danger: hex(0xff6b81),
    ok: hex(0x7ee0a1),
    git_modified: hex(0xe2c08d),
    git_added: hex(0x73c991),
    git_deleted: hex(0xc74e39),
    git_conflict: hex(0xe4676b),
    git_staged: hex(0x7fb0f0),
    warning: hex(0xf9e2af),
};

/// Tonos suaves, sin blanco puro: un fondo grande y brillante cansa la vista.
pub const LIGHT: Palette = Palette {
    light: true,
    bg: hex(0xe8e4de),
    bar: hex(0xe0dbd4),
    terminal: hex(0xf7f5f1),
    terminal_bar: hex(0xefece6),
    surface: hex(0xf7f5f1),
    panel: hex(0xefece6),
    pop: hex(0xfaf9f6),
    line: hex(0xd3ccc2),
    accent: hex(0x9a5530),
    accent_dim: hex(0xd0ab94),
    muted: hex(0x6d645b),
    text: hex(0x2e2925),
    accent_bg: hex(0xf0dfd3),
    accent_bg_dark: hex(0xe9d4c5),
    selection: hex(0xecd3c2),
    danger: hex(0xc92c47),
    ok: hex(0x17803f),
    git_modified: hex(0x8f5f00),
    git_added: hex(0x1f8f4e),
    git_deleted: hex(0xc0422d),
    git_conflict: hex(0xc92c47),
    git_staged: hex(0x2f6fc4),
    warning: hex(0x8f5f00),
};

static CURRENT: RwLock<Palette> = RwLock::new(DARK);

pub fn current() -> Palette {
    CURRENT.read().map_or(DARK, |p| *p)
}

pub fn set(palette: Palette) {
    if let Ok(mut current) = CURRENT.write() {
        *current = palette;
    }
}

/// La paleta de un modo, teñida si se da el color del sistema.
pub fn build(light: bool, accent: Option<[u8; 3]>) -> Palette {
    let base = if light { LIGHT } else { DARK };
    let Some(accent) = accent else {
        return base;
    };
    // Como en la app anterior: del color del sistema sale el matiz de todo; la luz (primer número)
    // la fija cada papel y la saturación no pasa del tope (segundo).
    let (chroma, hue) = chroma_hue(accent);
    let tone = |light_dark: f32, max_dark: f32, light_light: f32, max_light: f32| {
        let (l, max) = if light {
            (light_light, max_light)
        } else {
            (light_dark, max_dark)
        };
        from_oklch(l, chroma.min(max), hue)
    };
    // Editor, terminal y paneles; en oscuro, el marco de la ventana va más oscuro.
    let surface = tone(0.26, 0.015, 0.96, 0.012);
    let panel = tone(0.26, 0.015, 0.935, 0.016);
    let accent_bg = tone(0.33, 0.07, 0.87, 0.05);
    Palette {
        bg: tone(0.213, 0.012, 0.905, 0.022),
        bar: tone(0.24, 0.014, 0.885, 0.026),
        surface,
        panel,
        terminal: surface,
        terminal_bar: panel,
        pop: tone(0.285, 0.017, 0.975, 0.008),
        line: tone(0.36, 0.025, 0.84, 0.03),
        muted: tone(0.67, 0.045, 0.5, 0.04),
        text: tone(0.94, 0.014, 0.3, 0.03),
        accent: tone(0.82, 0.13, 0.45, 0.14),
        accent_bg,
        accent_bg_dark: tone(0.30, 0.06, 0.84, 0.05),
        selection: accent_bg,
        accent_dim: tone(0.62, 0.08, 0.75, 0.07),
        ..base
    }
}

fn linear(v: u8) -> f32 {
    let v = f32::from(v) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let v = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round() as u8
}

/// Saturación y matiz (en radianes) de un color, en el espacio OKLCH.
fn chroma_hue([r, g, b]: [u8; 3]) -> (f32, f32) {
    let (r, g, b) = (linear(r), linear(g), linear(b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (a.hypot(bb), bb.atan2(a))
}

fn from_oklch(light: f32, chroma: f32, hue: f32) -> Color32 {
    let (a, b) = (chroma * hue.cos(), chroma * hue.sin());
    let l = (light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (light - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    Color32::from_rgb(
        srgb(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        srgb(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        srgb(-0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s),
    )
}

#[cfg(test)]
#[path = "../../tests/ui/palette.rs"]
mod tests;
