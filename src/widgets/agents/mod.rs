//! El apartado «Agentes» de la barra lateral: los instalados, abrirlos y añadir otros.

pub mod icon;
mod tasks;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, FontId, Id, Key, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

use crate::functions::agents::{self, Agent};
use crate::functions::orchestra::{self, View};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, MUTED, OK, TEXT, overlay};

const ROW: f32 = 34.0;
const ICON: f32 = 20.0;
/// Cada cuánto se vuelve a mirar cuántos roles tiene el proyecto.
const ROLES_REFRESH: Duration = Duration::from_secs(2);
/// Cuántos ejecutables se muestran a la vez en el diálogo.
const SHOWN: usize = 60;

pub enum Event {
    Open(Agent),
    Notice(String),
    /// Ir al panel del agente con ese id.
    GoTo(String),
    ClearTasks,
    RunRoles(String),
}

/// El diálogo «Añadir agente».
#[derive(Default)]
struct Adding {
    name: String,
    command: String,
    filter: String,
    candidates: Vec<(String, PathBuf)>,
    error: String,
}

#[derive(Default)]
pub struct AgentsPanel {
    agents: Vec<Agent>,
    /// Último fotograma en el que se dibujó: al volver a verse se buscan otra vez.
    seen: Option<u64>,
    adding: Option<Adding>,
    events: Vec<Event>,
    tasks: tasks::Tasks,
    /// Roles del proyecto y cuándo se contaron.
    roles: usize,
    counted: Option<(PathBuf, Instant)>,
    /// El objetivo que se está escribiendo para lanzar los roles.
    goal: Option<String>,
}

impl AgentsPanel {
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Se lanzaron los roles: el diálogo ya no hace falta.
    pub fn close_roles(&mut self) {
        self.goal = None;
    }

    fn count_roles(&mut self, project: Option<&Path>) {
        let Some(project) = project else {
            self.roles = 0;
            return;
        };
        let fresh = self
            .counted
            .as_ref()
            .is_some_and(|(p, at)| p == project && at.elapsed() < ROLES_REFRESH);
        if !fresh {
            self.roles = orchestra::role_count(project);
            self.counted = Some((project.to_path_buf(), Instant::now()));
        }
    }

    /// `view` es lo del reparto de tareas; `None` si está desactivado.
    pub fn show(&mut self, ui: &mut Ui, project: Option<&Path>, view: Option<&View>) {
        let frame = ui.ctx().cumulative_frame_nr();
        if self.seen.is_none_or(|seen| frame > seen + 1) {
            self.agents = agents::detect();
        }
        self.seen = Some(frame);
        self.count_roles(project.filter(|_| view.is_some()));
        ui.add_space(6.0);
        self.header(ui);
        if self.agents.is_empty() {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new(t("ag.none")).size(12.0).color(MUTED.get()));
                });
        }
        let mut open = None;
        let mut remove = None;
        ScrollArea::vertical()
            .id_salt("agents")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for agent in &self.agents {
                    let (full, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    let rect = full.shrink2(vec2(6.0, 0.0));
                    let hovered = ui.rect_contains_pointer(rect);
                    if hovered {
                        ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
                    }
                    let y = rect.center().y;
                    let square = Rect::from_center_size(
                        pos2(rect.left() + 10.0 + ICON / 2.0, y),
                        vec2(ICON, ICON),
                    );
                    icon::paint(ui, square, &agent.name, &agent.command);
                    let mut right = rect.right() - 6.0;
                    let mut on_remove = false;
                    if agent.custom && hovered {
                        let button = Rect::from_center_size(pos2(right - 9.0, y), vec2(18.0, 18.0));
                        let b = ui.interact(
                            button,
                            Id::unique(("agent-remove", &agent.command)),
                            Sense::click(),
                        );
                        ui.painter().text(
                            button.center(),
                            Align2::CENTER_CENTER,
                            "×",
                            FontId::proportional(15.0),
                            if b.hovered() {
                                DANGER.get()
                            } else {
                                MUTED.get()
                            },
                        );
                        on_remove = b.hovered();
                        if b.on_hover_text(t("ag.removeTip")).clicked() {
                            remove = Some(agent.command.clone());
                        }
                        right = button.left() - 4.0;
                    }
                    let painter =
                        ui.painter_at(Rect::from_min_max(rect.min, pos2(right, rect.bottom())));
                    let name = painter.text(
                        pos2(square.right() + 10.0, y),
                        Align2::LEFT_CENTER,
                        &agent.name,
                        FontId::proportional(13.0),
                        TEXT.get(),
                    );
                    if agent.custom {
                        painter.text(
                            pos2(name.right() + 8.0, y),
                            Align2::LEFT_CENTER,
                            t("ag.custom"),
                            FontId::proportional(9.5),
                            MUTED.get(),
                        );
                    }
                    if response
                        .on_hover_text(agent.path.display().to_string())
                        .clicked()
                        && !on_remove
                    {
                        open = Some(agent.clone());
                    }
                }
                if self.roles > 0 && roles_button(ui, self.roles) {
                    self.goal = Some(String::new());
                }
                if let Some(view) = view {
                    self.tasks.show(ui, view, &mut self.events);
                }
            });
        if let Some(command) = remove {
            agents::remove(&command);
            self.agents = agents::detect();
        }
        if let Some(agent) = open {
            self.events.push(Event::Open(agent));
        }
    }

    /// Pide el objetivo común para lanzar todos los roles.
    fn roles_dialog(&mut self, ctx: &egui::Context) {
        let Some(goal) = &mut self.goal else {
            return;
        };
        let (mut run, mut cancel) = (false, false);
        let title = Some(t("fs.playTitle"));
        let closed = dialog::show(ctx, "roles-run", 440.0, title, |ui| {
            dialog::text(ui, t("fs.playBody"));
            // Antes que el campo, que si no se queda con el Enter.
            let send = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Enter));
            let edit = egui::TextEdit::multiline(goal).desired_rows(4);
            let field = ui.add(input::styled(edit, t("fs.playGoalPh")));
            if ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            let ready = !goal.trim().is_empty();
            run = send && ready;
            dialog::actions(ui, |ui| {
                run |= dialog::button(ui, t("fs.playRun"), Kind::Primary, ready).clicked();
                cancel = dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked();
            });
        });
        if run {
            let goal = goal.trim().to_owned();
            self.events.push(Event::RunRoles(goal));
        } else if cancel || closed {
            self.goal = None;
        }
    }

    /// Rótulo «AGENTES» y el botón «+».
    fn header(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        ui.painter().text(
            pos2(rect.left() + 14.0, rect.center().y),
            Align2::LEFT_CENTER,
            t("ag.title").to_uppercase(),
            FontId::proportional(10.0),
            MUTED.get(),
        );
        let button =
            Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(22.0, 22.0));
        let response = ui.interact(button, Id::unique("agent-add"), Sense::click());
        let color = if response.hovered() {
            ui.painter().rect_filled(button, 6.0, ACCENT_BG.get());
            ACCENT.get()
        } else {
            MUTED.get()
        };
        let (c, stroke) = (button.center(), Stroke::new(1.3, color));
        ui.painter()
            .line_segment([c - vec2(4.5, 0.0), c + vec2(4.5, 0.0)], stroke);
        ui.painter()
            .line_segment([c - vec2(0.0, 4.5), c + vec2(0.0, 4.5)], stroke);
        if response.on_hover_text(t("ag.addTip")).clicked() {
            self.adding = Some(Adding {
                candidates: agents::candidates(),
                ..Adding::default()
            });
        }
    }

    /// El diálogo se dibuja aunque se cambie de apartado.
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        self.roles_dialog(ctx);
        let Some(adding) = &mut self.adding else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        let closed = dialog::show(ctx, "agent-add", 500.0, Some(t("dlg.addAgent")), |ui| {
            dialog::text(ui, t("dlg.addAgentHelp"));
            ui.horizontal(|ui| {
                let (square, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                let command = adding.command.split_whitespace().next();
                icon::paint(ui, square, &adding.name, command.unwrap_or(&adding.name));
                dialog::field(ui, &mut adding.name, t("dlg.agentName"));
            });
            let command = dialog::field(ui, &mut adding.command, t("dlg.agentCommand"));
            save |= command.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let count = adding.candidates.len().to_string();
            dialog::field(
                ui,
                &mut adding.filter,
                &tv("dlg.searchExecutables", &[("n", &count)]),
            );
            let filter = adding.filter.to_lowercase();
            let mut shown = adding
                .candidates
                .iter()
                .filter(|(name, _)| name.to_lowercase().contains(&filter))
                .take(SHOWN)
                .peekable();
            if shown.peek().is_none() {
                let key = if adding.candidates.is_empty() {
                    "dlg.noExecFound"
                } else {
                    "dlg.noExecMatch"
                };
                dialog::text(ui, t(key));
            }
            let mut picked = None;
            ScrollArea::vertical()
                .id_salt("agent-candidates")
                .max_height(150.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (name, path) in shown {
                        let (rect, response) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                        if response.hovered() {
                            ui.painter().rect_filled(rect, 4.0, overlay(14));
                        }
                        ui.painter().text(
                            pos2(rect.left() + 8.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            name,
                            FontId::proportional(12.0),
                            TEXT.get(),
                        );
                        if response.on_hover_text(path.display().to_string()).clicked() {
                            picked = Some(name.clone());
                        }
                    }
                });
            if let Some(name) = picked {
                if adding.name.trim().is_empty() {
                    let mut chars = name.chars();
                    adding.name = chars
                        .next()
                        .map(|c| c.to_uppercase().chain(chars).collect())
                        .unwrap_or_default();
                }
                adding.command = name;
                adding.error.clear();
            }
            if !adding.error.is_empty() {
                ui.label(RichText::new(&adding.error).size(11.0).color(DANGER.get()));
            }
            dialog::actions(ui, |ui| {
                save |= dialog::button(ui, t("dlg.add"), Kind::Primary, true).clicked();
                cancel = dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked();
            });
        });
        if save {
            match agents::add(&adding.name, &adding.command) {
                Ok(message) => {
                    self.events.push(Event::Notice(message));
                    self.agents = agents::detect();
                    self.adding = None;
                }
                Err(error) => adding.error = error,
            }
        } else if cancel || closed {
            self.adding = None;
        }
    }
}

/// «Lanzar los roles (n)», a todo lo ancho.
fn roles_button(ui: &mut Ui, roles: usize) -> bool {
    ui.add_space(8.0);
    let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let rect = full.shrink2(vec2(10.0, 0.0));
    let alpha = if response.hovered() { 0.25 } else { 0.15 };
    ui.painter()
        .rect_filled(rect, 8.0, OK.get().gamma_multiply(alpha));
    let label = tv("pane.runRoles", &[("n", &roles.to_string())]);
    ui.painter_at(rect).text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("▶ {label}"),
        FontId::proportional(12.0),
        OK.get(),
    );
    response.clicked()
}
