//! Las novedades de la versión instalada (o de todas las que se saltó el usuario), como una
//! pestaña más del editor.

use std::path::Path;

use eframe::egui::{Frame, Margin, RichText, ScrollArea, Ui, vec2};

use crate::functions::system::changelog;
use crate::i18n::{self, tv};
use crate::ui::theme::{MUTED, TEXT};
use crate::widgets::editor::markdown;

const MAX_WIDTH: f32 = 760.0;

/// El título: la versión instalada y su nombre.
pub fn title() -> String {
    let version = tv("dlg.newsOf", &[("v", changelog::VERSION)]);
    let name = changelog::entries(i18n::english())
        .into_iter()
        .find(|e| e.version == changelog::VERSION)
        .map(|e| e.name)
        .unwrap_or_default();
    if name.is_empty() {
        version
    } else {
        format!("{version} · {name}")
    }
}

/// `since`: la versión desde la que se actualizó.
pub fn show(ui: &mut Ui, since: Option<&str>) {
    let entries = changelog::shown(
        changelog::entries(i18n::english()),
        since,
        changelog::VERSION,
    );
    ScrollArea::vertical()
        .id_salt("news")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            Frame::NONE
                .inner_margin(Margin::symmetric(32, 24))
                .show(ui, |ui| {
                    let width = ui.available_width().min(MAX_WIDTH);
                    let side = (ui.available_width() - width) / 2.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            let heading = RichText::new(title()).size(16.0).strong();
                            ui.label(heading.color(TEXT.get()));
                            for entry in &entries {
                                if entries.len() > 1 {
                                    let version = format!("v{} {}", entry.version, entry.name);
                                    let text = RichText::new(version).size(10.0).strong();
                                    ui.label(text.color(MUTED.get()));
                                }
                                ui.push_id(&entry.version, |ui| {
                                    markdown::inline(ui, entry.body.trim(), Path::new("."));
                                });
                            }
                        });
                    });
                });
        });
}
