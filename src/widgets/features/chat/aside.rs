//! El panel «Pregunta al margen» (/btw): una columna al lado del chat con su hilo y su caja. La
//! papelera borra el hilo; la × solo lo oculta.

use std::path::Path;

use eframe::egui::{
    self, Align, EventFilter, Frame, Id, Key, Layout, Margin, Modifiers, RichText, ScrollArea,
    Stroke, Ui, vec2,
};

use super::composer::{icon_button, send_button, tinted};
use super::{ChatPanel, View, message};
use crate::functions::chat::{Aside, Chat};
use crate::i18n::t;
use crate::ui::theme::{ACCENT, BG, DANGER, LINE, MUTED, PANEL, TEXT};
use crate::widgets::editor::markdown;

const WIDTH: f32 = 340.0;
/// Con menos sitio que esto, el panel tapa la conversación en vez de ponerse al lado.
const FITS: f32 = 560.0;

impl ChatPanel {
    /// Devuelve `true` si ocupa todo el sitio y la conversación no se dibuja.
    pub(super) fn aside(
        &mut self,
        ui: &mut Ui,
        chat: &mut Chat,
        project: &Path,
        view: &mut View,
    ) -> bool {
        let frame = Frame::NONE.fill(PANEL.get());
        if ui.available_width() < FITS {
            frame.show(ui, |ui| self.aside_body(ui, chat, project, view));
            return true;
        }
        egui::Panel::right(Id::unique("chat-btw"))
            .resizable(false)
            .exact_size(WIDTH)
            .frame(frame)
            .show(ui, |ui| self.aside_body(ui, chat, project, view));
        false
    }

    fn aside_body(&mut self, ui: &mut Ui, chat: &mut Chat, project: &Path, view: &mut View) {
        let id = Id::unique(("chat-btw-input", chat.id));
        self.inputs.push(id);
        let mut focus = std::mem::take(&mut self.focus_aside);
        let mut close = false;
        let mut send = false;
        // Antes del campo: Enter pregunta y Esc cierra.
        if ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                if i.modifiers.is_none() && i.consume_key(Modifiers::NONE, Key::Enter) {
                    send = true;
                }
                close |= i.consume_key(Modifiers::NONE, Key::Escape);
            });
        }

        egui::Panel::top(Id::unique("chat-btw-header"))
            .show_separator_line(false)
            .frame(
                Frame::NONE
                    .fill(BG.get())
                    .inner_margin(Margin::symmetric(8, 3)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let chat_icon = egui::include_image!("../../../../assets/menu/chat.svg");
                    ui.add(tinted(chat_icon, 13.0, ACCENT.get()));
                    let title = RichText::new(t("chat.btwTitle")).size(11.5).strong();
                    ui.label(title.color(TEXT.get()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let icon = egui::include_image!("../../../../assets/menu/close.svg");
                        close |= icon_button(ui, icon, t("chat.btwClose")).clicked();
                        let icon = egui::include_image!("../../../../assets/menu/delete.svg");
                        ui.add_enabled_ui(!chat.asides.is_empty(), |ui| {
                            if icon_button(ui, icon, t("chat.btwClear")).clicked() {
                                chat.clear_asides();
                            }
                        });
                    });
                });
            });

        egui::Panel::bottom(Id::unique("chat-btw-composer"))
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::same(8)))
            .show(ui, |ui| {
                Frame::NONE
                    .stroke(Stroke::new(1.0, ACCENT.get().gamma_multiply(0.4)))
                    .corner_radius(12.0)
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                            let ready = !view.aside.trim().is_empty();
                            let arrow =
                                egui::include_image!("../../../../assets/menu/arrow_up.svg");
                            send |= send_button(ui, arrow, t("chat.send"), ready);
                            let hint = RichText::new(t("chat.btwPlaceholder")).color(MUTED.get());
                            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                                let font = egui::TextStyle::Body.resolve(ui.style());
                                let job = message::marked(text.as_str(), font, wrap);
                                ui.painter().layout_job(job)
                            };
                            let field = ui.add(
                                egui::TextEdit::multiline(&mut view.aside)
                                    .layouter(&mut layouter)
                                    .id(id)
                                    .frame(Frame::NONE)
                                    .hint_text(hint)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(2)
                                    .event_filter(EventFilter {
                                        tab: false,
                                        horizontal_arrows: true,
                                        vertical_arrows: true,
                                        escape: true,
                                    }),
                            );
                            focus |= send;
                            if focus && !field.has_focus() {
                                field.request_focus();
                            }
                        });
                    });
            });

        ScrollArea::vertical()
            .id_salt("chat-btw-thread")
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                Frame::NONE
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = vec2(6.0, 8.0);
                        if chat.asides.is_empty() {
                            let note = RichText::new(t("chat.btwNote")).size(11.5);
                            ui.label(note.color(MUTED.get()));
                        }
                        for aside in &chat.asides {
                            ui.push_id(aside.id, |ui| one(ui, aside, project));
                        }
                    });
            });

        if send && !view.aside.trim().is_empty() {
            chat.ask_aside(&std::mem::take(&mut view.aside));
        }
        if close {
            chat.aside_open = false;
            self.focus = true;
        }
    }
}

/// Una pregunta con su respuesta.
fn one(ui: &mut Ui, aside: &Aside, project: &Path) {
    Frame::NONE
        .fill(BG.get())
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            let question = RichText::new(&aside.question).size(12.0);
            ui.label(question.color(TEXT.get()));
        });
    if !aside.answer.is_empty() {
        markdown::inline(ui, &aside.answer, project);
    }
    if let Some(error) = &aside.error {
        ui.label(RichText::new(error).size(11.5).color(DANGER.get()));
    }
    if !aside.done && aside.answer.is_empty() {
        let thinking = RichText::new(t("chat.thinking")).size(11.0);
        ui.label(thinking.color(MUTED.get()));
    }
}
