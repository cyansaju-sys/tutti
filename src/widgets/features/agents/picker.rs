//! «Abrir un agente»: buscar entre los instalados y elegir con las flechas o el ratón.

use eframe::egui::{self, Align2, FontId};

use crate::functions::ai::agents::{self, Agent};
use crate::i18n::t;
use crate::ui::search_dialog;
use crate::ui::theme::{MUTED, TEXT};

pub struct Picker {
    agents: Vec<Agent>,
    query: String,
    selected: usize,
}

pub enum Outcome {
    Open,
    Closed,
    Chosen(Agent),
}

impl Picker {
    pub fn new() -> Self {
        Self {
            agents: agents::detect(),
            query: String::new(),
            selected: 0,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let keys = search_dialog::Keys::take(ctx);
        let Self {
            agents,
            query,
            selected,
        } = self;
        let hint = t("dlg.pickAgent");
        let (chosen, closed) =
            search_dialog::show(ctx, "agent-picker", hint, query, |ui, query, field| {
                field.request_focus();
                let wanted = query.trim().to_lowercase();
                let found: Vec<&Agent> = agents
                    .iter()
                    .filter(|a| a.name.to_lowercase().contains(&wanted))
                    .collect();
                *selected = keys
                    .step(*selected, found.len())
                    .min(found.len().saturating_sub(1));
                if found.is_empty() {
                    let key = if agents.is_empty() {
                        "dlg.noAgents"
                    } else {
                        "dlg.noAgentMatch"
                    };
                    ui.label(t(key));
                }
                let mut chosen = None;
                search_dialog::list(ui, |ui| {
                    for (i, agent) in found.iter().enumerate() {
                        let (rect, response) = search_dialog::action_row(ui);
                        if i == *selected {
                            ui.painter().rect_stroke(
                                rect,
                                5.0,
                                (1.0, MUTED.get()),
                                egui::StrokeKind::Inside,
                            );
                            if keys.moved() {
                                response.scroll_to_me(None);
                            }
                        }
                        let font = FontId::proportional(12.0);
                        ui.painter().text(
                            rect.left_center() + egui::vec2(10.0, 0.0),
                            Align2::LEFT_CENTER,
                            &agent.name,
                            font.clone(),
                            TEXT.get(),
                        );
                        ui.painter().text(
                            rect.right_center() - egui::vec2(10.0, 0.0),
                            Align2::RIGHT_CENTER,
                            &agent.command,
                            font,
                            MUTED.get(),
                        );
                        if response.clicked() {
                            chosen = Some((*agent).clone());
                        }
                    }
                });
                chosen.or_else(|| {
                    keys.enter
                        .then(|| found.get(*selected).map(|a| (*a).clone()))
                        .flatten()
                })
            });
        match chosen {
            Some(agent) => Outcome::Chosen(agent),
            None if closed => Outcome::Closed,
            None => Outcome::Open,
        }
    }
}
