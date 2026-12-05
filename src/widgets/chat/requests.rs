//! Lo que el agente espera que se conteste: un permiso, unas preguntas o la aprobación de su plan.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use eframe::egui::{self, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use serde_json::{Map, Value};

use crate::functions::chat::conversation::{Ask, Permission, Plan};
use crate::functions::chat::{Chat, PlanAnswer};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT};
use crate::widgets::markdown;

/// Lo que se va eligiendo y escribiendo antes de enviar.
#[derive(Default)]
pub struct Draft {
    /// Opciones marcadas de cada pregunta.
    picked: HashMap<(String, usize), BTreeSet<usize>>,
    own: HashMap<(String, usize), String>,
    feedback: String,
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
        ui.push_id(&ask.id, |ui| questions(ui, chat, draft, &ask));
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

fn questions(ui: &mut Ui, chat: &mut Chat, draft: &mut Draft, ask: &Ask) {
    card(ui, |ui| {
        let mut answers = Map::new();
        for (i, question) in ask.questions.iter().enumerate() {
            let key = (ask.id.clone(), i);
            let header = RichText::new(&question.header)
                .size(10.0)
                .color(MUTED.get());
            ui.label(header);
            text(ui, &question.question, 12.0);
            let picked = draft.picked.entry(key.clone()).or_default();
            for (at, (label, detail)) in question.options.iter().enumerate() {
                let chosen = picked.contains(&at);
                let row = ui.selectable_label(chosen, RichText::new(label).size(12.0));
                if !detail.is_empty() {
                    let detail = RichText::new(detail).size(10.5).color(MUTED.get());
                    ui.add(egui::Label::new(detail).wrap());
                }
                if row.clicked() {
                    if !question.multi {
                        picked.clear();
                    }
                    if chosen {
                        picked.remove(&at);
                    } else {
                        picked.insert(at);
                    }
                }
            }
            let own = draft.own.entry(key).or_default();
            ui.add(input::single(own, t("chat.askOther")));
            let mut parts: Vec<&str> = picked
                .iter()
                .filter_map(|&at| question.options.get(at))
                .map(|o| o.0.as_str())
                .collect();
            if !own.trim().is_empty() {
                parts.push(own.trim());
            }
            if !parts.is_empty() {
                answers.insert(question.question.clone(), Value::from(parts.join(", ")));
            }
        }
        let ready = answers.len() == ask.questions.len();
        ui.horizontal(|ui| {
            if dialog::button(ui, t("chat.askSend"), Kind::Primary, ready).clicked() {
                chat.reply(&ask.id, Some(answers));
            }
            if dialog::button(ui, t("chat.askSkip"), Kind::Ghost, true).clicked() {
                chat.reply(&ask.id, None);
            }
        });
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
