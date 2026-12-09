//! El formulario de un rol, para crearlo o editarlo.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui};

use crate::functions::ai::agents::{self, Agent};
use crate::functions::orchestra::plan::{self, Role};
use crate::functions::orchestra::role_edit;
use crate::i18n::t;
use crate::ui::dialog::{self, Kind};
use crate::ui::input;
use crate::ui::theme::MUTED;

pub struct Form {
    /// El nombre que tenía el rol que se edita.
    editing: Option<String>,
    role: Role,
    /// Los demás roles, de los que puede depender.
    others: Vec<String>,
    agents: Vec<Agent>,
}

pub enum Outcome {
    Open,
    Closed,
    Saved(PathBuf),
    /// Se queda abierto para corregirlo.
    Failed(String),
}

fn caption(ui: &mut Ui, key: &str) {
    ui.label(RichText::new(t(key)).size(11.0).color(MUTED.get()));
}

impl Form {
    pub fn new(project: &Path, editing: Option<&str>) -> Self {
        let mut roles = plan::roles(project);
        let found = editing.and_then(|name| roles.iter().position(|r| r.name == name));
        let role = match found {
            Some(i) => roles.remove(i),
            None => Role {
                difficulty: "medium".into(),
                ..Role::default()
            },
        };
        Self {
            editing: found.map(|_| role.name.clone()),
            role,
            others: roles.into_iter().map(|r| r.name).collect(),
            agents: agents::detect(),
        }
    }

    fn fields(&mut self, ui: &mut Ui) {
        let role = &mut self.role;
        for (key, hint, value) in [
            ("rf.name", "rf.namePh", &mut role.title),
            ("rf.specialty", "rf.specialtyPh", &mut role.specialty),
            ("rf.deliverable", "rf.deliverablePh", &mut role.deliverable),
        ] {
            caption(ui, key);
            dialog::field(ui, value, t(hint));
        }
        caption(ui, "rf.description");
        let edit = TextEdit::multiline(&mut role.description).desired_rows(3);
        ui.add(input::styled(edit, t("rf.descriptionPh")));
        caption(ui, "rf.difficulty");
        ui.horizontal(|ui| {
            for (value, key) in [
                ("low", "rf.d.low"),
                ("medium", "rf.d.medium"),
                ("high", "rf.d.high"),
            ] {
                ui.radio_value(&mut role.difficulty, value.to_owned(), t(key));
            }
        });
        caption(ui, "rf.agent");
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut role.agent, String::new(), t("rf.agentAny"));
            for agent in &self.agents {
                ui.radio_value(&mut role.agent, agent.command.clone(), &agent.name);
            }
        });
        caption(ui, "rf.model");
        dialog::field(ui, &mut role.model, t("rf.modelPh"));
        caption(ui, "rf.dependsOn");
        if self.others.is_empty() {
            dialog::text(ui, t("rf.dependsEmpty"));
        }
        ui.horizontal_wrapped(|ui| {
            for other in &self.others {
                let mut on = role.depends_on.contains(other);
                if ui.checkbox(&mut on, other).changed() {
                    if on {
                        role.depends_on.push(other.clone());
                    } else {
                        role.depends_on.retain(|d| d != other);
                    }
                }
            }
        });
    }

    pub fn show(&mut self, ctx: &egui::Context, project: &Path) -> Outcome {
        let (title, accept) = match self.editing {
            Some(_) => ("rf.editTitle", "rf.save"),
            None => ("rf.title", "rf.create"),
        };
        let height = (ctx.content_rect().height() * 0.6).max(200.0);
        let mut outcome = Outcome::Open;
        let closed = dialog::show(ctx, "role-form", 480.0, Some(t(title)), |ui| {
            ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| self.fields(ui));
            dialog::actions(ui, |ui| {
                let ready = !self.role.title.trim().is_empty();
                if dialog::button(ui, t(accept), Kind::Primary, ready).clicked() {
                    let editing = self.editing.as_deref();
                    outcome = match role_edit::save(project, editing, &self.role) {
                        Ok(file) => Outcome::Saved(file),
                        Err(e) => Outcome::Failed(e),
                    };
                }
                if dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked() {
                    outcome = Outcome::Closed;
                }
            });
        });
        match outcome {
            Outcome::Open if closed => Outcome::Closed,
            other => other,
        }
    }
}
