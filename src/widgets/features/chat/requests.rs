//! Lo que el agente espera que se conteste: un permiso, unas preguntas o la aprobación de su plan.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use eframe::egui::{self, Color32, Frame, Margin, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use serde_json::{Map, Value};

use super::picker;
use crate::functions::chat::conversation::{Ask, Permission, Plan, Question};
use crate::functions::chat::{Chat, PlanAnswer};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, LINE, MUTED, PANEL, TEXT};
use crate::widgets::editor::markdown;

/// Lo que se va eligiendo y escribiendo antes de enviar.
#[derive(Default)]
pub struct Draft {
    /// Opciones marcadas de cada pregunta.
    picked: HashMap<(String, usize), BTreeSet<usize>>,
    own: HashMap<(String, usize), String>,
    feedback: String,
    /// El buscador de la pregunta que se muestra en un diálogo.
    pick: HashMap<String, picker::Pick>,
    /// La pregunta abierta de cada grupo de preguntas.
    tab: HashMap<String, usize>,
}

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(ACCENT_BG.get())
        .stroke(Stroke::new(1.0, ACCENT.get().gamma_multiply(0.5)))
        .corner_radius(10.0)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn text(ui: &mut Ui, text: impl Into<String>, size: f32) {
    ui.add(egui::Label::new(RichText::new(text.into()).size(size).color(TEXT.get())).wrap());
}

pub fn show(ui: &mut Ui, chat: &mut Chat, draft: &mut Draft, folder: &Path) {
    for permission in chat.conversation.permissions.clone() {
        ui.push_id(&permission.id, |ui| ask_permission(ui, chat, &permission));
    }
    for ask in chat.conversation.asks.clone() {
        match ask.questions.as_slice() {
            [question] if question.picker => dialog_question(ui, chat, draft, &ask.id, question),
            _ => {
                ui.push_id(&ask.id, |ui| questions(ui, chat, draft, &ask));
            }
        }
    }
    for plan in chat.conversation.plans.clone() {
        ui.push_id(&plan.id, |ui| approve_plan(ui, chat, draft, &plan, folder));
    }
}

fn ask_permission(ui: &mut Ui, chat: &mut Chat, permission: &Permission) {
    card(ui, |ui| {
        text(
            ui,
            tv("chat.wantsTool", &[("tool", &permission.tool)]),
            12.0,
        );
        if !permission.input.is_empty() {
            let input = RichText::new(&permission.input).monospace().size(11.0);
            ui.add(egui::Label::new(input.color(MUTED.get())).wrap());
        }
        ui.horizontal(|ui| {
            if dialog::button(ui, t("chat.allow"), Kind::Primary, true).clicked() {
                chat.answer(&permission.id, true, false);
            }
            if dialog::button(ui, t("chat.allowAlways"), Kind::Ghost, true)
                .on_hover_text(t("chat.allowAlwaysTip"))
                .clicked()
            {
                chat.answer(&permission.id, true, true);
            }
            if dialog::button(ui, t("chat.deny"), Kind::Ghost, true).clicked() {
                chat.answer(&permission.id, false, false);
            }
        });
    });
}

/// Una sola pregunta en un diálogo: con opciones, el buscador; sin ellas, un campo. Esc la omite.
fn dialog_question(ui: &mut Ui, chat: &mut Chat, draft: &mut Draft, id: &str, question: &Question) {
    let key = (id.to_owned(), 0);
    // `Some` cuando se cierra, con la respuesta si la hay.
    let mut done: Option<Option<String>> = None;
    if question.options.is_empty() {
        let own = draft.own.entry(key).or_default();
        let closed = dialog::show(ui.ctx(), id, 460.0, Some(&question.header), |ui| {
            dialog::text(ui, question.question.as_str());
            let field = ui.add(input::single(own, "").password(question.secret));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            let ready = !own.trim().is_empty();
            dialog::actions(ui, |ui| {
                let send = dialog::button(ui, t("chat.askSend"), Kind::Primary, ready).clicked();
                if (send || enter) && ready {
                    done = Some(Some(own.trim().to_owned()));
                }
                if dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked() {
                    done = Some(None);
                }
            });
        });
        if closed {
            done.get_or_insert(None);
        }
    } else {
        let section = |at: usize| {
            let found = question.sections.iter().rev().find(|(from, _)| *from <= at);
            found.map_or("", |(_, title)| title.as_str())
        };
        let items: Vec<_> = question
            .options
            .iter()
            .enumerate()
            .map(|(at, (label, detail))| picker::Item {
                label,
                detail,
                section: section(at),
                right: "",
                tone: picker::Tone::Muted,
                checked: false,
            })
            .collect();
        let pick = draft.pick.entry(id.to_owned()).or_default();
        done = picker::show(ui.ctx(), id, &question.question, &items, pick)
            .map(|chosen| chosen.map(|at| question.options[at].0.clone()));
    }
    if let Some(answer) = done {
        chat.reply(
            id,
            answer.map(|a| Map::from_iter([(question.question.clone(), Value::from(a))])),
        );
        // Lo escrito no se queda en memoria: puede ser una clave.
        draft.own.retain(|(ask, _), _| ask != id);
        draft.pick.remove(id);
    }
}

/// Una opción como en la app anterior: fila con borde, marcador (círculo o casilla), nombre y detalle.
fn option_row(ui: &mut Ui, label: &str, detail: &str, multi: bool, on: bool) -> egui::Response {
    let border = if on {
        ACCENT.get().gamma_multiply(0.7)
    } else {
        LINE.get()
    };
    let frame = Frame::NONE
        .fill(if on {
            PANEL.get()
        } else {
            Color32::TRANSPARENT
        })
        .stroke(Stroke::new(1.0, border))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (mark, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                let mark = mark.translate(vec2(0.0, 2.0));
                let radius = if multi { 3.0 } else { 7.0 };
                let painter = ui.painter();
                if on {
                    painter.rect_filled(mark, radius, ACCENT.get());
                    let c = mark.center();
                    let tick = [
                        c + vec2(-3.0, 0.5),
                        c + vec2(-1.0, 2.5),
                        c + vec2(3.0, -2.5),
                    ];
                    painter.add(egui::Shape::line(tick.to_vec(), Stroke::new(1.6, BG.get())));
                } else {
                    painter.rect_stroke(
                        mark,
                        radius,
                        Stroke::new(1.0, LINE.get()),
                        egui::StrokeKind::Inside,
                    );
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    text(ui, label, 12.0);
                    if !detail.is_empty() {
                        let detail = RichText::new(detail).size(10.5).color(MUTED.get());
                        ui.add(egui::Label::new(detail).wrap());
                    }
                });
            });
        });
    let row = ui.interact(
        frame.response.rect,
        frame.response.id.with("row"),
        Sense::click(),
    );
    row.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Varias preguntas o una con opciones: pestañas si hay más de una, una opción única pasa a la
/// siguiente pregunta, y todas se envían juntas.
fn questions(ui: &mut Ui, chat: &mut Chat, draft: &mut Draft, ask: &Ask) {
    card(ui, |ui| {
        let count = ask.questions.len();
        let answer_of = |draft: &Draft, i: usize| -> String {
            let key = (ask.id.clone(), i);
            let question = &ask.questions[i];
            let mut parts: Vec<&str> = draft
                .picked
                .get(&key)
                .into_iter()
                .flatten()
                .filter_map(|&at| question.options.get(at))
                .map(|o| o.0.as_str())
                .collect();
            if let Some(own) = draft
                .own
                .get(&key)
                .map(|o| o.trim())
                .filter(|o| !o.is_empty())
            {
                parts.push(own);
            }
            parts.join(", ")
        };
        let tab = (*draft.tab.entry(ask.id.clone()).or_default()).min(count - 1);
        if count > 1 {
            ui.horizontal_wrapped(|ui| {
                for (i, question) in ask.questions.iter().enumerate() {
                    let mark = if answer_of(draft, i).is_empty() {
                        ""
                    } else {
                        "✓ "
                    };
                    let title = RichText::new(format!("{mark}{}", question.header)).size(11.0);
                    if ui.selectable_label(i == tab, title).clicked() {
                        draft.tab.insert(ask.id.clone(), i);
                    }
                }
            });
            ui.separator();
        }
        let question = &ask.questions[tab];
        let key = (ask.id.clone(), tab);
        if count == 1 {
            let header = RichText::new(&question.header)
                .size(10.0)
                .color(MUTED.get());
            ui.label(header);
        }
        text(ui, &question.question, 12.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        let mut advance = false;
        for (at, (label, detail)) in question.options.iter().enumerate() {
            let picked = draft.picked.entry(key.clone()).or_default();
            let chosen = picked.contains(&at);
            if option_row(ui, label, detail, question.multi, chosen).clicked() {
                if question.multi {
                    if !picked.remove(&at) {
                        picked.insert(at);
                    }
                } else {
                    picked.clear();
                    if !chosen {
                        picked.insert(at);
                        advance = tab + 1 < count;
                    }
                }
            }
        }
        let own = draft.own.entry(key).or_default();
        let hint = if question.secret {
            ""
        } else {
            t("chat.askOther")
        };
        ui.add(input::single(own, hint).password(question.secret));
        if advance {
            draft.tab.insert(ask.id.clone(), tab + 1);
        }
        let answers: Vec<String> = (0..count).map(|i| answer_of(draft, i)).collect();
        let ready = answers.iter().all(|a| !a.is_empty());
        let mut done = false;
        ui.horizontal(|ui| {
            if dialog::button(ui, t("chat.askSend"), Kind::Primary, ready).clicked() {
                let map = ask
                    .questions
                    .iter()
                    .zip(&answers)
                    .map(|(q, a)| (q.question.clone(), Value::from(a.as_str())));
                chat.reply(&ask.id, Some(Map::from_iter(map)));
                done = true;
            }
            if dialog::button(ui, t("chat.askSkip"), Kind::Ghost, true).clicked() {
                chat.reply(&ask.id, None);
                done = true;
            }
        });
        // Lo escrito no se queda en memoria: puede ser una clave.
        if done {
            draft.own.retain(|(id, _), _| id != &ask.id);
            draft.picked.retain(|(id, _), _| id != &ask.id);
            draft.tab.remove(&ask.id);
        }
    });
}

fn approve_plan(ui: &mut Ui, chat: &mut Chat, draft: &mut Draft, plan: &Plan, folder: &Path) {
    card(ui, |ui| {
        text(ui, t("chat.planTitle"), 12.5);
        ScrollArea::vertical()
            .id_salt("plan")
            .max_height((ui.ctx().content_rect().height() * 0.35).max(120.0))
            .show(ui, |ui| markdown::inline(ui, &plan.plan, folder));
        ui.add(input::single(&mut draft.feedback, t("chat.planFeedback")));
        let mut answer = None;
        ui.horizontal_wrapped(|ui| {
            if dialog::button(ui, t("chat.planApproveEdits"), Kind::Primary, true).clicked() {
                answer = Some(PlanAnswer::ApproveEdits);
            }
            if dialog::button(ui, t("chat.planApprove"), Kind::Ghost, true).clicked() {
                answer = Some(PlanAnswer::Approve);
            }
            if dialog::button(ui, t("chat.planRevise"), Kind::Ghost, true).clicked() {
                answer = Some(PlanAnswer::Revise(draft.feedback.clone()));
            }
        });
        if let Some(answer) = answer {
            draft.feedback.clear();
            chat.plan_reply(&plan.id, answer);
        }
    });
}
