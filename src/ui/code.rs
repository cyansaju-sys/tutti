//! Convierte los tramos de color en texto maquetable.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};

use crate::functions::editor::highlight::Highlighter;
use crate::ui::theme::TEXT;

/// El código en `font`, coloreado si se conoce el lenguaje.
pub fn job(highlighter: Option<&mut Highlighter>, text: &str, font: FontId) -> LayoutJob {
    let plain = |text: &str| {
        let mut job = LayoutJob::default();
        job.append(text, 0.0, TextFormat::simple(font.clone(), TEXT.get()));
        job
    };
    let Some(spans) = highlighter.and_then(|h| h.spans(text)) else {
        return plain(text);
    };
    let mut job = LayoutJob::default();
    let mut at = 0;
    for span in spans {
        let [r, g, b] = span.color;
        let format = TextFormat::simple(font.clone(), Color32::from_rgb(r, g, b));
        job.append(&text[at..at + span.len], 0.0, format);
        at += span.len;
    }
    job
}
