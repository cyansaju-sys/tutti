//! Elegir de una lista larga (los proveedores y modelos de OpenCode) con el buscador de la app.

use eframe::egui::{self, Align2, FontId, RichText, Ui, pos2};

use crate::i18n::t;
use crate::ui::search_dialog::{self, Keys};
use crate::ui::theme::{ACCENT, MUTED, TEXT};

/// Lo escrito en el buscador y la fila marcada.
#[derive(Default)]
pub struct Pick {
    query: String,
    index: usize,
}

pub struct Item<'a> {
    pub label: &'a str,
    pub detail: &'a str,
    /// El título bajo el que va; vacío, ninguno.
    pub section: &'a str,
}

/// Las posiciones de los que contienen lo buscado, en su orden.
fn found(items: &[Item], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let fits = |text: &str| text.to_lowercase().contains(&query);
    (0..items.len())
        .filter(|&i| fits(items[i].label) || fits(items[i].detail))
        .collect()
}

/// `Some` cuando hay que cerrarlo, con la posición elegida si la hay.
pub fn show(
    ctx: &egui::Context,
    id: &str,
    hint: &str,
    items: &[Item],
    pick: &mut Pick,
) -> Option<Option<usize>> {
    let keys = Keys::take(ctx);
    let mut query = std::mem::take(&mut pick.query);
    let (chosen, closed) = search_dialog::show(ctx, id, hint, &mut query, |ui, query, field| {
        field.request_focus();
        if field.changed() {
            pick.index = 0;
        }
        list(ui, items, &found(items, query), &mut pick.index, keys)
    });
    pick.query = query;
    match chosen {
        Some(at) => Some(Some(at)),
        None => closed.then_some(None),
    }
}

fn list(
    ui: &mut Ui,
    items: &[Item],
    found: &[usize],
    index: &mut usize,
    keys: Keys,
) -> Option<usize> {
    if found.is_empty() {
        let text = if items.is_empty() {
            t("oc.loading")
        } else {
            t("oc.noMatch")
        };
        ui.add_space(6.0);
        ui.label(RichText::new(text).size(12.0).color(MUTED.get()));
        ui.add_space(6.0);
        return None;
    }
    *index = keys.step((*index).min(found.len() - 1), found.len());
    let mut chosen = keys.enter.then(|| found[*index]);
    let mut hovered = None;
    search_dialog::list(ui, |ui| {
        let mut section = "";
        for (row, &at) in found.iter().enumerate() {
            let item = &items[at];
            if item.section != section {
                section = item.section;
                ui.add_space(6.0);
                ui.label(RichText::new(section).size(11.0).color(ACCENT.get()));
            }
            let (rect, response) = search_dialog::row(ui, Some(row == *index));
            if row == *index && keys.moved() {
                response.scroll_to_me(None);
            }
            if response.hovered() && ui.input(|i| i.pointer.is_moving()) {
                hovered = Some(row);
            }
            let painter = ui.painter_at(rect);
            let drawn = painter.text(
                pos2(rect.left() + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                item.label,
                FontId::proportional(12.0),
                TEXT.get(),
            );
            painter.text(
                pos2(drawn.right() + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                item.detail,
                FontId::proportional(10.5),
                MUTED.get(),
            );
            if response.clicked() {
                chosen = Some(at);
            }
        }
    });
    if let Some(row) = hovered {
        *index = row;
    }
    chosen
}

#[cfg(test)]
#[path = "../../../../tests/widgets/features/chat/picker.rs"]
mod tests;
