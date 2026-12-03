//! La lista de atajos. Solo los que esta versión atiende.

use eframe::egui::{self, Align, FontId, Layout, RichText, ScrollArea, Ui, vec2};

use crate::i18n::t;
use crate::ui::dialog;
use crate::ui::theme::{MUTED, TEXT, overlay};

/// (clave del apartado, [(teclas, clave de lo que hacen)]). Las teclas que empiezan por «key.»
/// también se traducen.
const SECTIONS: [(&str, &[(&str, &str)]); 3] = [
    (
        "sc.files",
        &[
            ("Ctrl + S", "sc.save"),
            ("Ctrl + W", "sc.closeTab"),
            ("Ctrl + E", "sc.quickOpen"),
            ("Ctrl + Shift + P", "sc.quickOpen"),
            ("Ctrl + K  Ctrl + O", "sc.openFolder"),
        ],
    ),
    (
        "sc.tree.title",
        &[
            ("↑ ↓", "sc.move"),
            ("Shift + ↑ ↓", "sc.extend"),
            ("key.del", "sc.delete"),
        ],
    ),
    (
        "sc.general",
        &[
            ("Ctrl + Shift + N", "title.file.newWindow"),
            ("Ctrl + Shift + C", "sc.copyTerminal"),
            ("Ctrl + V", "sc.pasteTerminal"),
            ("Ctrl + Q", "sc.quitApp"),
        ],
    ),
];

/// Devuelve si hay que cerrarlo.
pub fn show(ctx: &egui::Context) -> bool {
    let height = (ctx.content_rect().height() * 0.6).max(200.0);
    dialog::show(ctx, "shortcuts", 560.0, Some(t("dlg.shortcuts")), |ui| {
        ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .show(ui, list);
    })
}

fn list(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;
    for (title, items) in SECTIONS {
        ui.add_space(10.0);
        ui.label(
            RichText::new(t(title).to_uppercase())
                .size(10.0)
                .color(MUTED.get()),
        );
        for (keys, what) in items {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(RichText::new(t(what)).size(12.0).color(TEXT.get()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let keys = if keys.starts_with("key.") {
                            t(keys)
                        } else {
                            keys
                        };
                        let keys = RichText::new(keys)
                            .font(FontId::monospace(11.0))
                            .color(MUTED.get())
                            .background_color(overlay(13));
                        ui.label(keys);
                    });
                },
            );
        }
    }
}
