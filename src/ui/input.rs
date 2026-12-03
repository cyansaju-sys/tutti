//! El campo de texto de la app anterior: un velo suave sin borde, con aire alrededor del texto.

use eframe::egui::{FontId, Frame, Margin, RichText, TextBuffer, TextEdit};

use crate::ui::theme::{MUTED, TEXT, overlay};

/// Fondo y relleno. El relleno va aquí: egui ignora `TextEdit::margin` si el campo tiene marco propio.
pub fn frame() -> Frame {
    Frame::NONE
        .fill(overlay(10))
        .corner_radius(6.0)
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

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    #[test]
    fn the_field_keeps_its_padding() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        let mut height = 0.0;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            height = ui.add(single(&mut text, "Nombre")).rect.height();
        });
        output.textures_delta.clear();
        assert!((30.0..=36.0).contains(&height), "alto: {height}");
    }
}
