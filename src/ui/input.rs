//! El campo de texto de la app anterior: un velo suave sin borde, con aire alrededor del texto.

use eframe::egui::{Button, FontId, Frame, Margin, RichText, TextBuffer, TextEdit, Ui, vec2};

use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT, overlay};

/// Fondo y relleno. El relleno va aquí: egui ignora `TextEdit::margin` si el campo tiene marco propio.
pub fn frame() -> Frame {
    Frame::NONE
        .fill(overlay(10))
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(10, 9))
}

/// Da el estilo a un campo ya creado (de una línea o de varias).
pub fn styled<'a>(edit: TextEdit<'a>, hint: &str) -> TextEdit<'a> {
    edit.hint_text(RichText::new(hint).color(MUTED.get().gamma_multiply(0.85)))
        .font(FontId::proportional(12.0))
        .text_color(TEXT.get())
        .frame(frame())
        .desired_width(f32::INFINITY)
}

/// Campo de una línea.
pub fn single<'a>(value: &'a mut dyn TextBuffer, hint: &str) -> TextEdit<'a> {
    styled(TextEdit::singleline(value), hint)
}

/// Campo bajo, para buscar y reemplazar.
pub fn slim<'a>(value: &'a mut dyn TextBuffer, hint: &str) -> TextEdit<'a> {
    single(value, hint).frame(slim_frame())
}

pub fn slim_frame() -> Frame {
    frame().inner_margin(Margin::symmetric(8, 3))
}

/// Opción de una búsqueda (Aa, ab, .*): botón de dos estados.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str, tip: &str) {
    let color = if *on { ACCENT.get() } else { MUTED.get() };
    let mut button = Button::new(RichText::new(label).monospace().size(10.5).color(color))
        .min_size(vec2(22.0, 20.0));
    button = if *on {
        button.fill(ACCENT_BG.get())
    } else {
        button.frame_when_inactive(false)
    };
    if ui.add(button).on_hover_text(tip).clicked() {
        *on = !*on;
    }
}

#[cfg(test)]
#[path = "../../tests/ui/input.rs"]
mod tests;
