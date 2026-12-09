//! Selector de ramas al estilo de VS Code (crear, crear desde…, desproteger) y árboles de trabajo.

use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, FontId, Image, Key, Painter, Pos2, Response, RichText, Sense, Shape,
    Stroke, Ui, pos2, vec2,
};

use super::{Event, Git, icon_branch};
use crate::functions::ai::agents::{self, Agent};
use crate::functions::git::ago;
use crate::functions::git::branches::{self, Branch, Worktree};
use crate::i18n::{t, tv};
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::search_dialog;
use crate::ui::theme::{ACCENT, DANGER, MUTED, TEXT, overlay};

#[derive(Clone, PartialEq)]
enum View {
    Branches,
    /// Elegir de qué rama sale la nueva, o a cuál ir sin crear ninguna.
    Base {
        detach: bool,
    },
    /// El nombre de la rama nueva.
    Name {
        base: Option<String>,
    },
    Worktrees,
    /// Elegir la rama del árbol nuevo; con `agent`, después se abre un agente en él.
    WorktreeBranch {
        agent: bool,
    },
    /// Elegir el agente que trabajará en un árbol.
    Agent {
        dir: PathBuf,
        label: String,
    },
}

pub struct Picker {
    view: View,
    query: String,
    branches: Vec<Branch>,
    worktrees: Vec<Worktree>,
    focus: bool,
    /// Worktree que se está por quitar: si ya hay que forzarlo, y la pregunta.
    removing: Option<(Worktree, bool, Confirm)>,
    /// Los agentes instalados; se buscan al llegar a elegir uno.
    agents: Vec<Agent>,
}

/// Lo que se eligió en la lista.
enum Pick {
    View(View),
    Branch(Branch),
    Create(String),
    Worktree(Worktree),
    Remove(Worktree),
    Agent(Agent),
}

impl Picker {
    pub fn new(git: &Git) -> Option<Self> {
        let top = git.top()?;
        Some(Self {
            view: View::Branches,
            query: String::new(),
            branches: branches::list(&top).unwrap_or_default(),
            worktrees: branches::worktrees(&top),
            focus: true,
            removing: None,
            agents: Vec::new(),
        })
    }

    fn go(&mut self, view: View) {
        if matches!(view, View::Agent { .. }) {
            self.agents = agents::detect();
        }
        self.view = view;
        self.query.clear();
        self.focus = true;
    }

    /// Dibuja el diálogo; devuelve `false` cuando hay que cerrarlo.
    pub fn show(&mut self, ctx: &egui::Context, git: &mut Git) -> bool {
        let hint = self.hint();
        let mut query = std::mem::take(&mut self.query);
        let (pick, closed) =
            search_dialog::show(ctx, "git-picker", hint, &mut query, |ui, query, field| {
                self.query.clone_from(query);
                self.content(ui, field)
            });
        self.query = query;
        self.remove_dialog(ctx, git);
        match pick {
            Some(Pick::View(view)) => self.go(view),
            Some(pick) => return self.apply(ctx, git, pick),
            None => {}
        }
        !closed
    }

    /// Lo que pide el buscador en cada paso.
    fn hint(&self) -> &'static str {
        match &self.view {
            View::Branches => t("br.placeholder"),
            View::Base { detach: true } => t("br.pickDetach"),
            View::Base { detach: false } => t("br.pickBase"),
            View::Name { .. } => t("br.namePlaceholder"),
            View::Worktrees => t("wt.placeholder"),
            View::WorktreeBranch { .. } => t("wt.pickBranch"),
            View::Agent { .. } => t("dlg.pickAgent"),
        }
    }

    fn content(&mut self, ui: &mut Ui, input: Response) -> Option<Pick> {
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        // Con la pregunta encima, el foco es suyo.
        let lost = self.removing.is_none() && ui.memory(|m| m.focused().is_none());
        if std::mem::take(&mut self.focus) || lost {
            input.request_focus();
        }
        let name = self.query.trim().replace(' ', "-");
        let query = name.to_lowercase();
        let taken = self.branches.iter().any(|b| !b.remote && b.name == name);
        let mut pick = None;

        if let View::Name { base } = &self.view {
            let from = base
                .clone()
                .or_else(|| {
                    self.branches
                        .iter()
                        .find(|b| b.current)
                        .map(|b| b.name.clone())
                })
                .unwrap_or_else(|| "HEAD".into());
            let problem = if !name.is_empty() && !branches::valid_name(&name) {
                Some(t("br.invalid"))
            } else {
                taken.then_some(t("br.taken"))
            };
            let (text, color) = match problem {
                Some(p) => (p.to_owned(), DANGER.get()),
                None => (tv("br.willCreate", &[("from", &from)]), MUTED.get()),
            };
            ui.label(RichText::new(text).size(11.0).color(color));
            return (enter && problem.is_none() && !name.is_empty()).then_some(Pick::Create(name));
        }

        if let View::Agent { label, .. } = &self.view {
            let title = tv("wt.pickAgent", &[("name", label)]);
            ui.label(RichText::new(title).size(11.0).color(MUTED.get()));
            let found: Vec<&Agent> = self
                .agents
                .iter()
                .filter(|a| a.name.to_lowercase().contains(self.query.trim()))
                .collect();
            if found.is_empty() {
                let none = RichText::new(t("dlg.noAgentMatch")).size(11.0);
                ui.label(none.color(MUTED.get()));
            }
            search_dialog::list(ui, |ui| {
                for a in &found {
                    if row(ui, None, &a.name, "", &a.command, false, false).0 {
                        pick = Some(Pick::Agent((*a).clone()));
                    }
                }
            });
            return pick.or_else(|| {
                let first = found.first().map(|a| Pick::Agent((*a).clone()));
                first.filter(|_| enter)
            });
        }

        // La primera fila que coincide es la que elige Enter.
        let mut first = None;
        search_dialog::list(ui, |ui| {
            let action = |ui: &mut Ui, text: &str| row(ui, None, text, "", "", false, false).0;
            match &self.view {
                View::Branches if name.is_empty() => {
                    if action(ui, &format!("+ {}", t("br.createNew"))) {
                        pick = Some(Pick::View(View::Name { base: None }));
                    }
                    if action(ui, &format!("+ {}", t("br.createFrom"))) {
                        pick = Some(Pick::View(View::Base { detach: false }));
                    }
                    if action(ui, t("br.detach")) {
                        pick = Some(Pick::View(View::Base { detach: true }));
                    }
                    if action(ui, t("br.worktrees")) {
                        pick = Some(Pick::View(View::Worktrees));
                    }
                }
                View::Branches if !taken => {
                    if action(
                        ui,
                        &format!("+ {}", tv("br.createNamed", &[("name", &name)])),
                    ) {
                        pick = Some(Pick::Create(name.clone()));
                    }
                }
                View::Worktrees => {
                    for (key, agent) in [("wt.new", false), ("wt.newAgent", true)] {
                        if action(ui, &format!("+ {}", t(key))) {
                            pick = Some(Pick::View(View::WorktreeBranch { agent }));
                        }
                    }
                }
                View::WorktreeBranch { .. }
                    if !name.is_empty()
                        && !taken
                        && action(
                            ui,
                            &format!("+ {}", tv("wt.createNamed", &[("name", &name)])),
                        ) =>
                {
                    pick = Some(Pick::Create(name.clone()));
                }
                _ => {}
            }

            if self.view == View::Worktrees {
                for w in &self.worktrees {
                    let path = w.path.display().to_string();
                    if !path.to_lowercase().contains(&query) {
                        continue;
                    }
                    let tags: Vec<&str> = [
                        (w.current, t("wt.current")),
                        (w.main, t("wt.main")),
                        (w.locked, t("wt.locked")),
                        (w.prunable, t("wt.prunable")),
                    ]
                    .iter()
                    .filter_map(|(on, t)| on.then_some(*t))
                    .collect();
                    let title = w.branch.as_deref().unwrap_or(t("wt.detached"));
                    let removable = !w.main && !w.current;
                    let (clicked, remove, agent) = row(
                        ui,
                        None,
                        title,
                        &format!("{} • {path}", w.hash),
                        &tags.join(", "),
                        !w.prunable,
                        removable,
                    );
                    first.get_or_insert_with(|| Pick::Worktree(w.clone()));
                    if agent {
                        pick = Some(Pick::View(View::Agent {
                            dir: w.path.clone(),
                            label: name_of(w),
                        }));
                    } else if remove {
                        pick = Some(Pick::Remove(w.clone()));
                    } else if clicked {
                        pick = Some(Pick::Worktree(w.clone()));
                    }
                }
                return;
            }
            // Primero las locales y después las remotas.
            let mut found: Vec<&Branch> = self
                .branches
                .iter()
                .filter(|b| b.name.to_lowercase().contains(&query))
                .filter(|b| {
                    !matches!(self.view, View::WorktreeBranch { .. })
                        || (!b.remote
                            && !self
                                .worktrees
                                .iter()
                                .any(|w| w.branch.as_ref() == Some(&b.name)))
                })
                .collect();
            // La ordenación es estable: dentro de cada grupo siguen las más recientes primero.
            found.sort_by_key(|b| b.remote);
            let mut group = None;
            for b in found {
                if group != Some(b.remote) {
                    group = Some(b.remote);
                    header(
                        ui,
                        t(if b.remote {
                            "br.remoteGroup"
                        } else {
                            "br.group"
                        }),
                    );
                }
                let detail = format!("{} • {} • {}", b.author, b.hash, b.subject);
                let tag = if b.current {
                    format!("{} · {}", t("br.current"), ago(b.time))
                } else {
                    ago(b.time)
                };
                first.get_or_insert_with(|| Pick::Branch(b.clone()));
                let icon = if b.remote { Icon::Remote } else { Icon::Local };
                if row(ui, Some(icon), &b.name, &detail, &tag, false, false).0 {
                    pick = Some(Pick::Branch(b.clone()));
                }
            }
        });
        if enter && pick.is_none() {
            let creating = !name.is_empty()
                && !taken
                && matches!(self.view, View::Branches | View::WorktreeBranch { .. })
                && first.is_none();
            pick = if creating {
                Some(Pick::Create(name))
            } else {
                first
            };
        }
        pick
    }

    fn apply(&mut self, ctx: &egui::Context, git: &mut Git, pick: Pick) -> bool {
        match pick {
            Pick::View(_) => return true,
            Pick::Agent(agent) => {
                if let View::Agent { dir, label } = &self.view {
                    git.push(Event::OpenAgentIn {
                        dir: dir.clone(),
                        label: label.clone(),
                        agent,
                    });
                }
            }
            Pick::Create(name) => match &self.view {
                View::WorktreeBranch { agent } => {
                    let agent = *agent;
                    return self.create_worktree(git, name, true, agent);
                }
                View::Name { base } => {
                    let base = base.clone();
                    git.run(ctx, t("br.creating"), None, move |top| {
                        branches::create(top, &name, base.as_deref())
                    });
                }
                _ => git.run(ctx, t("br.creating"), None, move |top| {
                    branches::create(top, &name, None)
                }),
            },
            Pick::Branch(b) => match &self.view {
                View::WorktreeBranch { agent } => {
                    let agent = *agent;
                    return self.create_worktree(git, b.name, false, agent);
                }
                View::Base { detach: false } => {
                    self.go(View::Name { base: Some(b.name) });
                    return true;
                }
                View::Base { detach: true } => {
                    git.run(ctx, t("br.switching"), None, move |top| {
                        branches::checkout_detached(top, &b.name)
                    });
                }
                _ if b.current => {}
                _ => git.run(ctx, t("br.switching"), None, move |top| {
                    branches::checkout(top, &b.name, b.remote)
                }),
            },
            Pick::Worktree(w) => {
                if !w.current {
                    git.push(Event::OpenProject(w.path));
                }
            }
            Pick::Remove(w) => {
                let question = Confirm::new(
                    tv("wt.confirmRemove", &[("name", &name_of(&w))]),
                    t("wt.removeTitle"),
                );
                self.removing = Some((w, false, question));
                ctx.request_repaint();
                return true;
            }
        }
        false
    }

    /// Crea el árbol y lo abre como proyecto o, con `agent`, pasa a elegir quién trabaja en él.
    /// Devuelve si el diálogo sigue abierto.
    fn create_worktree(&mut self, git: &mut Git, branch: String, new: bool, agent: bool) -> bool {
        let Some(top) = git.top() else {
            return false;
        };
        // Crear el árbol es local y rápido; hace falta su carpeta para abrirlo.
        match branches::add_worktree(&top, &branch, new) {
            Ok(folder) => {
                git.push(Event::Notice {
                    error: false,
                    text: tv("wt.created", &[("dir", &folder.display().to_string())]),
                });
                if agent {
                    self.go(View::Agent {
                        dir: folder,
                        label: branch,
                    });
                    return true;
                }
                git.push(Event::OpenProject(folder));
            }
            Err(text) => git.push(Event::Notice { error: true, text }),
        }
        false
    }

    /// Pregunta antes de quitar un worktree y, si tiene cambios, vuelve a preguntar antes de forzar.
    fn remove_dialog(&mut self, ctx: &egui::Context, git: &mut Git) {
        let Some((_, _, question)) = &mut self.removing else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        let Some((w, force, _)) = self.removing.take() else {
            return;
        };
        let Some(top) = git.top() else {
            return;
        };
        if answer != Answer::Accept {
            return;
        }
        let result = branches::remove_worktree(&top, &w.path, force);
        let dirty = result.as_ref().is_err_and(|e| {
            ["modified", "untracked", "contains"]
                .iter()
                .any(|word| e.contains(word))
        });
        if dirty && !force {
            let question = Confirm::new(
                tv("wt.confirmForce", &[("name", &name_of(&w))]),
                t("wt.removeAndLose"),
            )
            .danger();
            self.removing = Some((w, true, question));
            ctx.request_repaint();
            return;
        }
        git.push(match result {
            Ok(()) => Event::Notice {
                error: false,
                text: t("wt.removed").into(),
            },
            Err(text) => Event::Notice { error: true, text },
        });
        self.worktrees = branches::worktrees(&top);
    }
}

fn name_of(w: &Worktree) -> String {
    w.branch
        .clone()
        .unwrap_or_else(|| w.path.display().to_string())
}

/// Rótulo de un grupo de ramas, con una raya que lo separa de lo de arriba.
fn header(ui: &mut Ui, title: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.top() + 3.0,
        Stroke::new(1.0, overlay(15)),
    );
    ui.painter().text(
        pos2(rect.left() + 8.0, rect.bottom() - 8.0),
        Align2::LEFT_CENTER,
        title.to_uppercase(),
        FontId::proportional(10.0),
        MUTED.get(),
    );
}

#[derive(Clone, Copy)]
enum Icon {
    Local,
    /// Una nube: la rama está en el remoto.
    Remote,
}

fn cloud(painter: &Painter, c: Pos2, color: Color32) {
    let at = |x: f32, y: f32| c + vec2(x, y);
    let mut points = vec![at(-4.0, 4.0)];
    // Tres arcos (izquierdo, de arriba y derecho), con el ángulo en grados.
    for (center, radius, from, to) in [
        (at(-4.0, 1.0), 3.0, 90.0_f32, 250.0_f32),
        (at(-0.5, -0.5), 4.0, 195.0, 340.0),
        (at(4.0, 1.5), 2.5, 275.0, 450.0),
    ] {
        points.extend((0..=6).map(|i| {
            let angle = (from + (to - from) * i as f32 / 6.0).to_radians();
            center + radius * vec2(angle.cos(), angle.sin())
        }));
    }
    painter.add(Shape::closed_line(points, Stroke::new(1.2, color)));
}

/// Fila de la lista: icono (si lo lleva), título y etiqueta arriba y, debajo, el detalle. Devuelve
/// (pulsada, quitar, abrir un agente).
fn row(
    ui: &mut Ui,
    icon: Option<Icon>,
    title: &str,
    detail: &str,
    tag: &str,
    agentable: bool,
    removable: bool,
) -> (bool, bool, bool) {
    // Las acciones no llevan ni icono ni detalle.
    let (rect, response) = if icon.is_none() && detail.is_empty() {
        search_dialog::action_row(ui)
    } else {
        search_dialog::row(ui, None)
    };
    let mut right = rect.right() - 8.0;
    let mut remove = false;
    if removable {
        let r = egui::Rect::from_center_size(pos2(right - 8.0, rect.center().y), vec2(18.0, 18.0));
        let close = ui.interact(r, response.id.with("remove"), Sense::click());
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(15.0),
            if close.hovered() {
                DANGER.get()
            } else {
                MUTED.get()
            },
        );
        remove = close.on_hover_text(t("wt.remove")).clicked();
        right -= 24.0;
    }
    let mut agent = false;
    if agentable {
        let r = egui::Rect::from_center_size(pos2(right - 8.0, rect.center().y), vec2(18.0, 18.0));
        let open = ui.interact(r, response.id.with("agent"), Sense::click());
        let tint = if open.hovered() {
            ACCENT.get()
        } else {
            MUTED.get()
        };
        Image::new(egui::include_image!(
            "../../../../assets/sidebar/agents.svg"
        ))
        .tint(tint)
        .paint_at(ui, r.shrink(2.0));
        agent = open.on_hover_text(t("wt.openAgent")).clicked();
        right -= 24.0;
    }
    let painter = ui.painter_at(rect);
    // Sin detalle, el título va centrado.
    let y = if detail.is_empty() {
        rect.center().y
    } else {
        rect.top() + 11.0
    };
    let mut x = rect.left() + 10.0;
    if let Some(icon) = icon {
        let color = if response.hovered() {
            ACCENT.get()
        } else {
            MUTED.get()
        };
        let center = pos2(rect.left() + search_dialog::ICON_X, rect.center().y);
        match icon {
            Icon::Local => icon_branch(&painter, center, color),
            Icon::Remote => cloud(&painter, center, color),
        }
        x = rect.left() + search_dialog::TEXT_X;
    }
    painter.text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0),
        TEXT.get(),
    );
    painter.text(
        pos2(right, y),
        Align2::RIGHT_CENTER,
        tag,
        FontId::proportional(10.0),
        ACCENT.get(),
    );
    painter.text(
        pos2(x, rect.top() + 26.0),
        Align2::LEFT_CENTER,
        detail,
        FontId::proportional(10.5),
        MUTED.get(),
    );
    (response.clicked() && !remove && !agent, remove, agent)
}

#[cfg(test)]
#[path = "../../../../tests/widgets/features/git/picker.rs"]
mod tests;
