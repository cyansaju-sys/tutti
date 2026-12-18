//! La barra de subagentes: encima de la caja, plegable, con los de la última petición.

use eframe::egui::{self, Align2, FontId, Frame, Margin, Rect, ScrollArea, Sense, Stroke, Ui};
use eframe::egui::{pos2, vec2};

use super::message::{is_subagent, subagent_state};
use crate::functions::chat::conversation::{Conversation, Message, Role};
use crate::i18n::{t, tv};
use crate::ui::glyphs::{chevron, typing_dots};
use crate::ui::theme::{ACCENT, DANGER, LINE, MUTED, TEXT, overlay};

const ROW: f32 = 24.0;

/// Los subagentes lanzados desde el último mensaje del usuario y los anteriores que sigan
/// trabajando, cada uno con si está en marcha.
fn current(conversation: &Conversation) -> Vec<(&Message, bool)> {
    let messages = &conversation.messages;
    let since = messages
        .iter()
        .rposition(|m| m.role == Role::User)
        .unwrap_or(0);
    messages
        .iter()
        .enumerate()
        .filter(|(_, m)| is_subagent(m))
        .map(|(at, m)| {
            // Sin vuelta en marcha, uno sin resultado ya no está trabajando.
            let busy = subagent_state(m) == "running" && (m.task.is_some() || conversation.running);
            (at, m, busy)
        })
        .filter(|&(at, _, busy)| busy || at > since)
        .map(|(_, m, busy)| (m, busy))
        .collect()
}

/// La barra, si hay subagentes. `closed` recuerda si está plegada y, al pulsar uno, se
/// despliega su bloque en la conversación (`open`).
pub(super) fn show(
    ui: &mut Ui,
    conversation: &Conversation,
    closed: &mut bool,
    open: &mut std::collections::HashSet<u64>,
) {
    let list = current(conversation);
    if list.is_empty() {
        return;
    }
    let busy = list.iter().filter(|(_, busy)| *busy).count();
    Frame::NONE
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(10.0)
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 1.0;
            if header(ui, list.len(), busy, *closed).clicked() {
                *closed = !*closed;
            }
            if *closed {
                return;
            }
            ScrollArea::vertical()
                .id_salt("chat-subagents")
                .max_height(ROW * 5.0)
                .show(ui, |ui| {
                    for (message, busy) in list {
                        if row(ui, message, busy).clicked() {
                            open.insert(message.id);
                        }
                    }
                });
        });
    ui.add_space(6.0);
}

/// Cuántos son y cuántos siguen en marcha; al pulsarla se pliega o se despliega.
fn header(ui: &mut Ui, total: usize, busy: usize, closed: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, overlay(10));
    }
    let at = pos2(rect.left() + 13.0, rect.center().y);
    if busy > 0 {
        typing_dots(ui, at, ACCENT.get());
    } else {
        icon(ui, at, MUTED.get());
    }
    let mut text = format!("{} {total}", t("hub.subagents"));
    if busy > 0 {
        text = format!(
            "{text} · {}",
            tv("chat.subActive", &[("n", &busy.to_string())])
        );
    }
    ui.painter().text(
        pos2(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(11.5),
        TEXT.get(),
    );
    let arrow = pos2(rect.right() - 12.0, rect.center().y);
    chevron(ui.painter(), arrow, !closed, MUTED.get());
    response
}

fn icon(ui: &Ui, center: egui::Pos2, tint: egui::Color32) {
    egui::Image::new(egui::include_image!(
        "../../../../assets/menu/smart_toy.svg"
    ))
    .tint(tint)
    .paint_at(ui, Rect::from_center_size(center, vec2(12.0, 12.0)));
}

/// Un subagente: en qué está, lo que se le encargó y cuántas herramientas lleva.
fn row(ui: &mut Ui, message: &Message, busy: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let hot = response.hovered();
    if hot {
        ui.painter().rect_filled(rect, 6.0, overlay(10));
    }
    let at = pos2(rect.left() + 13.0, rect.center().y);
    if busy {
        typing_dots(ui, at, ACCENT.get());
    } else if subagent_state(message) == "failed" {
        icon(ui, at, DANGER.get());
    } else {
        icon(ui, at, MUTED.get());
    }
    let mut right = rect.right() - 8.0;
    if let Some(task) = message.task.as_ref().filter(|task| task.tools > 0) {
        let drawn = ui.painter().text(
            pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            tv("chat.subTools", &[("n", &task.tools.to_string())]),
            FontId::proportional(10.5),
            MUTED.get(),
        );
        right = drawn.left() - 8.0;
    }
    // Lo que se le encargó; si no viene, el tipo de agente.
    let label = [Some(message.detail.as_str()), message.sub.as_deref()]
        .into_iter()
        .flatten()
        .find(|text| !text.is_empty())
        .unwrap_or(&message.text)
        .replace('\n', " ");
    let clip = Rect::from_min_max(rect.min, pos2(right, rect.bottom()));
    ui.painter_at(clip).text(
        pos2(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        &label,
        FontId::proportional(11.5),
        if hot { TEXT.get() } else { MUTED.get() },
    );
    response.on_hover_text(label)
}
