//! El diálogo de crear un Power eligiendo qué MCP, steering, skills y hooks se copian en él.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui::{self, RichText, ScrollArea, Ui};

use crate::functions::orchestra::power_create::{self, Draft, Sources};
use crate::i18n::t;
use crate::ui::dialog::{self, Kind};
use crate::ui::theme::{MUTED, TEXT};

pub struct Dialog {
    sources: Sources,
    draft: Draft,
    global: bool,
}

pub enum Outcome {
    Open,
    Closed,
    /// Con el nombre del Power.
    Created(String),
    /// Se queda abierto para corregirlo.
    Failed(String),
}

fn group(ui: &mut Ui, title: &str, items: &[(String, String)], picked: &mut BTreeSet<String>) {
    if items.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(title).size(11.0).color(MUTED.get()));
    for (id, label) in items {
        let mut on = picked.contains(id);
        let text = RichText::new(label).size(12.0).color(TEXT.get());
        if ui.checkbox(&mut on, text).changed() {
            if on {
                picked.insert(id.clone());
            } else {
                picked.remove(id);
            }
        }
    }
}

fn same(names: &[String]) -> Vec<(String, String)> {
    names.iter().map(|n| (n.clone(), n.clone())).collect()
}

impl Dialog {
    pub fn new(project: Option<&Path>) -> Self {
        Self {
            sources: power_create::sources(project),
            draft: Draft::default(),
            global: project.is_none(),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, project: Option<&Path>) -> Outcome {
        let Self {
            sources,
            draft,
            global,
        } = self;
        let mcp: Vec<(String, String)> = sources
            .mcp
            .iter()
            .map(|(name, agents)| {
                let agents: Vec<&str> = agents.iter().map(|a| a.name()).collect();
                (name.clone(), format!("{name}  ·  {}", agents.join(", ")))
            })
            .collect();
        let mut outcome = Outcome::Open;
        let closed = dialog::show(
            ctx,
            "power-create",
            460.0,
            Some(t("powers.createTitle")),
            |ui| {
                dialog::field(ui, &mut draft.name, t("powers.name"));
                dialog::field(ui, &mut draft.description, t("powers.description"));
                dialog::field(ui, &mut draft.keywords, t("powers.keywords"));
                ui.label(RichText::new(t("powers.createHint")).size(12.0));
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(project.is_some(), |ui| {
                        ui.radio_value(global, false, t("powers.project"));
                    });
                    ui.radio_value(global, true, t("powers.global"));
                });
                ui.label(RichText::new(t("powers.include")).size(12.0).strong());
                ScrollArea::vertical()
                    .max_height(220.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let nothing = mcp.is_empty()
                            && sources.steering.is_empty()
                            && sources.skills.is_empty()
                            && sources.hooks.is_empty();
                        if nothing {
                            dialog::text(ui, t("powers.noneToInclude"));
                        }
                        group(ui, t("powers.secMcp"), &mcp, &mut draft.mcp);
                        let steering = &sources.steering;
                        group(ui, t("powers.secSteering"), steering, &mut draft.steering);
                        let skills = same(&sources.skills);
                        group(ui, t("powers.secSkills"), &skills, &mut draft.skills);
                        let hooks = same(&sources.hooks);
                        group(ui, t("powers.secHooks"), &hooks, &mut draft.hooks);
                    });
                if !draft.mcp.is_empty() {
                    ui.checkbox(&mut draft.with_values, t("powers.withValues"));
                    dialog::text(ui, t("powers.withValuesHint"));
                }
                dialog::actions(ui, |ui| {
                    let ready = draft.ready();
                    if dialog::button(ui, t("powers.create"), Kind::Primary, ready).clicked() {
                        outcome = match power_create::create(project, *global, draft) {
                            Ok(_) => Outcome::Created(draft.name.trim().to_owned()),
                            Err(e) => Outcome::Failed(e),
                        };
                    }
                    if dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked() {
                        outcome = Outcome::Closed;
                    }
                });
            },
        );
        match outcome {
            Outcome::Open if closed => Outcome::Closed,
            other => other,
        }
    }
}
