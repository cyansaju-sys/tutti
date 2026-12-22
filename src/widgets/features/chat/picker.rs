//! Elegir de una lista larga (los proveedores y modelos de OpenCode) con el buscador de la app.

use eframe::egui::{self, Align2, FontId, RichText, Ui, pos2};

use crate::i18n::t;
use crate::ui::search_dialog::{self, Keys};
use crate::ui::theme::{ACCENT, DANGER, MUTED, OK, TEXT, WARNING};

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
    /// Alineado a la derecha de la fila (el estado); vacío, nada.
    pub right: &'a str,
    pub tone: Tone,
}

/// El color del texto de la derecha.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Tone {
    #[default]
    Muted,
    Ok,
    Bad,
    Warn,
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
    match show_keys(ctx, id, hint, items, pick, false) {
        Some(Pressed::Enter(at)) => Some(Some(at)),
        Some(Pressed::Close) => Some(None),
        _ => None,
    }
}

/// Lo que pasó en una lista que sigue abierta tras elegir.
#[derive(PartialEq, Eq, Debug)]
pub enum Pressed {
    /// Enter o un clic sobre esa posición.
    Enter(usize),
    /// La barra espaciadora sobre esa posición.
    Space(usize),
    Close,
}

/// Como `show`, pero la lista no se cierra al elegir: devuelve cada pulsación. Con `space` la barra
/// espaciadora también actúa (y no escribe un espacio en el buscador).
pub fn show_keys(
    ctx: &egui::Context,
    id: &str,
    hint: &str,
    items: &[Item],
    pick: &mut Pick,
    space: bool,
) -> Option<Pressed> {
    let keys = Keys::take(ctx);
    // El espacio se quita también como texto, para que el buscador no lo escriba.
    let spaced = space
        && ctx.input_mut(|i| {
            let pressed = i.consume_key(egui::Modifiers::NONE, egui::Key::Space);
            i.events
                .retain(|e| !matches!(e, egui::Event::Text(text) if text == " "));
            pressed
        });
    let mut query = std::mem::take(&mut pick.query);
    let (chosen, closed) = search_dialog::show(ctx, id, hint, &mut query, |ui, query, field| {
        field.request_focus();
        if field.changed() {
            pick.index = 0;
        }
        let found = found(items, query);
        let chosen = list(ui, items, &found, &mut pick.index, keys);
        match (chosen, spaced, found.is_empty()) {
            (None, true, false) => Some(Pressed::Space(found[pick.index.min(found.len() - 1)])),
            (chosen, _, _) => chosen.map(Pressed::Enter),
        }
    });
    pick.query = query;
    match chosen {
        Some(pressed) => Some(pressed),
        None => closed.then_some(Pressed::Close),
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
            if !item.right.is_empty() {
                let color = match item.tone {
                    Tone::Muted => MUTED.get(),
                    Tone::Ok => OK.get(),
                    Tone::Bad => DANGER.get(),
                    Tone::Warn => WARNING.get(),
                };
                painter.text(
                    pos2(rect.right() - 8.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    item.right,
                    FontId::proportional(11.0),
                    color,
                );
            }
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
