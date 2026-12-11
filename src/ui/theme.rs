#![allow(dead_code)] // la paleta se irá usando según se añadan widgets

use eframe::egui::{self, Color32, CornerRadius, Stroke};

use crate::functions::{editor::highlight, system::appearance, system::prefs};
use crate::ui::palette::{self, Palette};

/// Un color de la paleta en uso: `TEXT.get()` da el del tema actual.
#[derive(Clone, Copy)]
pub struct Role(fn(&Palette) -> Color32);

impl Role {
    pub fn get(self) -> Color32 {
        (self.0)(&palette::current())
    }
}

pub const BG: Role = Role(|p| p.bg);
pub const BAR: Role = Role(|p| p.bar);
pub const TERMINAL: Role = Role(|p| p.terminal);
pub const TERMINAL_BAR: Role = Role(|p| p.terminal_bar);
pub const SURFACE: Role = Role(|p| p.surface);
pub const PANEL: Role = Role(|p| p.panel);
pub const POP: Role = Role(|p| p.pop);
pub const LINE: Role = Role(|p| p.line);
pub const ACCENT: Role = Role(|p| p.accent);
pub const ACCENT_DIM: Role = Role(|p| p.accent_dim);
pub const MUTED: Role = Role(|p| p.muted);
pub const TEXT: Role = Role(|p| p.text);
pub const ACCENT_BG: Role = Role(|p| p.accent_bg);
pub const ACCENT_BG_DARK: Role = Role(|p| p.accent_bg_dark);
pub const DANGER: Role = Role(|p| p.danger);
pub const OK: Role = Role(|p| p.ok);
pub const GIT_MODIFIED: Role = Role(|p| p.git_modified);
pub const GIT_ADDED: Role = Role(|p| p.git_added);
pub const GIT_DELETED: Role = Role(|p| p.git_deleted);
pub const GIT_CONFLICT: Role = Role(|p| p.git_conflict);
pub const GIT_STAGED: Role = Role(|p| p.git_staged);
pub const WARNING: Role = Role(|p| p.warning);

/// Radio de las esquinas de la ventana: ninguno si ocupa toda la pantalla.
pub fn window_radius(ctx: &egui::Context) -> u8 {
    let full = ctx.input(|i| {
        i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
    });
    if full { 0 } else { 10 }
}

/// Opacidad de una sombra: en el tema claro, mucho más suave.
pub fn shadow(alpha: u8) -> Color32 {
    Color32::from_black_alpha(if is_light() { alpha / 4 } else { alpha })
}

/// Velo translúcido (`bg-ov/N` de la app anterior): blanco en oscuro, negro en claro.
pub fn overlay(alpha: u8) -> Color32 {
    if is_light() {
        Color32::from_black_alpha(alpha)
    } else {
        Color32::from_white_alpha(alpha)
    }
}

pub fn is_light() -> bool {
    palette::current().light
}

/// Fuentes de la terminal: DejaVu Sans Mono y los símbolos Nerd Font (iconos de prompts como powerlevel10k).
fn fonts(ctx: &egui::Context, editor: Option<Vec<u8>>) {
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
    // La fuente que haya elegido el usuario para el editor, por delante de las monoespaciadas.
    if let Some(bytes) = editor {
        let mut family = defs.families[&egui::FontFamily::Monospace].clone();
        family.insert(0, EDITOR_FONT.into());
        defs.font_data.insert(
            EDITOR_FONT.into(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        defs.families
            .insert(egui::FontFamily::Name(EDITOR_FONT.into()), family);
    }
    ctx.set_fonts(defs);
}

const EDITOR_FONT: &str = "editor";

/// Carga (o quita, con `None`) la fuente elegida para el editor.
pub fn set_editor_font(ctx: &egui::Context, families: Option<&str>) {
    let bytes = families
        .and_then(prefs::font_file)
        .and_then(|file| std::fs::read(file).ok())
        // egui no admite un archivo que no sea una fuente: se comprueba la cabecera.
        .filter(|b| {
            [&[0, 1, 0, 0][..], b"OTTO", b"true", b"ttcf"]
                .iter()
                .any(|magic| b.starts_with(magic))
        });
    fonts(ctx, bytes);
}

/// La familia con la que se escribe en el editor.
pub fn editor_family(ctx: &egui::Context) -> egui::FontFamily {
    let own = egui::FontFamily::Name(EDITOR_FONT.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&own)) {
        own
    } else {
        egui::FontFamily::Monospace
    }
}

pub fn apply(ctx: &egui::Context) {
    set_editor_font(ctx, prefs::editor_font().as_deref());
    visuals(ctx);
}

/// El tema que se elige: claro, oscuro o el del sistema.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pref {
    Dark,
    Light,
    System,
}

impl Pref {
    pub const ALL: [Pref; 3] = [Pref::Dark, Pref::Light, Pref::System];

    /// Como se guarda en los ajustes.
    pub fn id(self) -> &'static str {
        match self {
            Pref::Dark => "dark",
            Pref::Light => "light",
            Pref::System => "system",
        }
    }
}

pub fn saved() -> Pref {
    let saved = prefs::theme();
    Pref::ALL
        .into_iter()
        .find(|p| Some(p.id()) == saved.as_deref())
        .unwrap_or(Pref::Dark)
}

/// Pinta con este tema; `accent` es el color del sistema, si se sigue.
pub fn set(ctx: &egui::Context, pref: Pref, accent: Option<[u8; 3]>) {
    let light = match pref {
        Pref::Dark => false,
        Pref::Light => true,
        Pref::System => appearance::system_light()
            .unwrap_or_else(|| ctx.system_theme() == Some(egui::Theme::Light)),
    };
    let palette = palette::build(light, accent);
    if palette != palette::current() {
        palette::set(palette);
        highlight::set_light(light);
        visuals(ctx);
        ctx.request_repaint();
    }
}

fn visuals(ctx: &egui::Context) {
    let theme = if is_light() {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    let mut v = theme.default_visuals();
    v.panel_fill = BG.get();
    // Menús flotantes como `Menu.tsx`: bg-pop/75, borde ov/8, rounded-md y sombra 0 6 18.
    let pop = POP.get();
    v.window_fill = Color32::from_rgba_unmultiplied(pop.r(), pop.g(), pop.b(), 245);
    v.window_stroke = Stroke::new(1.0, overlay(20));
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(12);
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: shadow(100),
    };
    v.override_text_color = None;
    v.text_cursor.stroke = Stroke::new(1.5, ACCENT.get());
    // Lo que egui pinta con su azul de fábrica: selección de texto, enlaces y avisos.
    v.selection = egui::style::Selection {
        bg_fill: palette::current().selection,
        stroke: Stroke::new(1.0, ACCENT.get()),
    };
    v.hyperlink_color = ACCENT.get();
    v.warn_fg_color = WARNING.get();
    v.error_fg_color = DANGER.get();
    if is_light() {
        // Los campos y los fondos sutiles de egui son blanco puro en claro: aquí, los de la paleta.
        v.extreme_bg_color = SURFACE.get();
        v.faint_bg_color = overlay(8);
    }

    let radius = CornerRadius::same(8);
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
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED.get());
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, MUTED.get());
    v.widgets.hovered.weak_bg_fill = overlay(26);
    v.widgets.hovered.bg_fill = overlay(26);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT.get());
    v.widgets.active.weak_bg_fill = overlay(38);
    v.widgets.active.bg_fill = overlay(38);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT.get());
    v.widgets.open.weak_bg_fill = overlay(26);
    v.widgets.open.bg_fill = overlay(26);
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT.get());
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, v);
    ctx.all_styles_mut(|style| {
        style.spacing.menu_margin = egui::Margin::same(6);
        // Como en la app anterior (`user-select: none`): los rótulos no se seleccionan; solo los
        // campos y el contenido que lo pida.
        style.interaction.selectable_labels = false;
    });
}
