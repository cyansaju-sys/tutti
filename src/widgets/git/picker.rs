//! Selector de ramas al estilo de VS Code (crear, crear desde…, desproteger) y árboles de trabajo.

use eframe::egui::{
    self, Align2, Color32, FontId, Key, Painter, Pos2, Response, RichText, Sense, Shape, Stroke,
    Ui, pos2, vec2,
};

use super::{Event, Git, icon_branch};
use crate::functions::git::ago;
use crate::functions::git::branches::{self, Branch, Worktree};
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
    /// Elegir la rama del árbol nuevo.
    WorktreeBranch,
}

pub struct Picker {
    view: View,
    query: String,
    branches: Vec<Branch>,
    worktrees: Vec<Worktree>,
    focus: bool,
    /// Worktree que se está por quitar: si ya hay que forzarlo, y la pregunta.
    removing: Option<(Worktree, bool, Confirm)>,
}

/// Lo que se eligió en la lista.
enum Pick {
    View(View),
    Branch(Branch),
    Create(String),
    Worktree(Worktree),
    Remove(Worktree),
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
        })
    }

    fn go(&mut self, view: View) {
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
            View::Branches => {
                "Selecciona una rama para cambiarte o escribe un nombre para crear una"
            }
            View::Base { detach: true } => "Elige la rama o commit al que ir (sin crear rama)",
            View::Base { detach: false } => "Elige la rama base de la nueva rama",
            View::Name { .. } => "Nombre de la rama nueva (feat/mi-rama)",
            View::Worktrees => "Elige un worktree para abrirlo, o crea uno nuevo",
            View::WorktreeBranch => "Elige la rama del worktree, o escribe una nueva",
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
                Some("Nombre no válido: sin espacios, «..», ni empezar con «-»")
            } else {
                taken.then_some("Ya existe una rama con ese nombre")
            };
            let (text, color) = match problem {
                Some(p) => (p.to_owned(), DANGER.get()),
                None => (
                    format!("Se creará desde {from} y te cambiarás a ella. Enter para confirmar."),
                    MUTED.get(),
                ),
            };
            ui.label(RichText::new(text).size(11.0).color(color));
            return (enter && problem.is_none() && !name.is_empty()).then_some(Pick::Create(name));
        }

        // La primera fila que coincide es la que elige Enter.
        let mut first = None;
        search_dialog::list(ui, |ui| {
            let action = |ui: &mut Ui, text: &str| row(ui, None, text, "", "", false).0;
            match &self.view {
                View::Branches if name.is_empty() => {
                    if action(ui, "+ Crear nueva rama…") {
                        pick = Some(Pick::View(View::Name { base: None }));
                    }
                    if action(ui, "+ Crear nueva rama a partir de…") {
                        pick = Some(Pick::View(View::Base { detach: false }));
                    }
                    if action(ui, "Desproteger desasociación…") {
                        pick = Some(Pick::View(View::Base { detach: true }));
                    }
                    if action(ui, "Árboles de trabajo (worktrees)…") {
                        pick = Some(Pick::View(View::Worktrees));
                    }
                }
                View::Branches if !taken => {
                    if action(ui, &format!("+ Crear la rama «{name}»")) {
                        pick = Some(Pick::Create(name.clone()));
                    }
                }
                View::Worktrees if action(ui, "+ Nuevo worktree…") => {
                    pick = Some(Pick::View(View::WorktreeBranch));
                }
                View::WorktreeBranch
                    if !name.is_empty()
                        && !taken
                        && action(ui, &format!("+ Crear rama «{name}» en un worktree nuevo")) =>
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
                        (w.current, "abierto"),
                        (w.main, "principal"),
                        (w.locked, "bloqueado"),
                        (w.prunable, "falta la carpeta"),
                    ]
                    .iter()
                    .filter_map(|(on, t)| on.then_some(*t))
                    .collect();
                    let title = w.branch.as_deref().unwrap_or("HEAD suelto");
                    let removable = !w.main && !w.current;
                    let (clicked, remove) = row(
                        ui,
                        None,
                        title,
                        &format!("{} • {path}", w.hash),
                        &tags.join(", "),
                        removable,
                    );
                    first.get_or_insert_with(|| Pick::Worktree(w.clone()));
                    if remove {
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
                    self.view != View::WorktreeBranch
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
                    header(ui, if b.remote { "ramas remotas" } else { "ramas" });
                }
                let detail = format!("{} • {} • {}", b.author, b.hash, b.subject);
                let tag = if b.current {
                    format!("actual · {}", ago(b.time))
                } else {
                    ago(b.time)
                };
                first.get_or_insert_with(|| Pick::Branch(b.clone()));
                let icon = if b.remote { Icon::Remote } else { Icon::Local };
                if row(ui, Some(icon), &b.name, &detail, &tag, false).0 {
                    pick = Some(Pick::Branch(b.clone()));
                }
            }
        });
        if enter && pick.is_none() {
            let creating = !name.is_empty()
                && !taken
                && matches!(self.view, View::Branches | View::WorktreeBranch)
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
        let worktree = |git: &mut Git, branch: String, new: bool| {
            let Some(top) = git.top() else {
                return;
            };
            // Crear el árbol es local y rápido; hace falta su carpeta para abrirlo.
            match branches::add_worktree(&top, &branch, new) {
                Ok(folder) => {
                    git.push(Event::Notice {
                        error: false,
                        text: format!("Worktree creado en {}", folder.display()),
                    });
                    git.push(Event::OpenProject(folder));
                }
                Err(text) => git.push(Event::Notice { error: true, text }),
            }
        };
        match pick {
            Pick::View(_) => return true,
            Pick::Create(name) => match &self.view {
                View::WorktreeBranch => worktree(git, name, true),
                View::Name { base } => {
                    let base = base.clone();
                    git.run(ctx, "Creando la rama…", None, move |top| {
                        branches::create(top, &name, base.as_deref())
                    });
                }
                _ => git.run(ctx, "Creando la rama…", None, move |top| {
                    branches::create(top, &name, None)
                }),
            },
            Pick::Branch(b) => match &self.view {
                View::WorktreeBranch => worktree(git, b.name, false),
                View::Base { detach: false } => {
                    self.go(View::Name { base: Some(b.name) });
                    return true;
                }
                View::Base { detach: true } => {
                    git.run(ctx, "Cambiando…", None, move |top| {
                        branches::checkout_detached(top, &b.name)
                    });
                }
                _ if b.current => {}
                _ => git.run(ctx, "Cambiando de rama…", None, move |top| {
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
                    format!(
                        "¿Quitar el worktree «{}»? Se borra su carpeta (la rama se conserva).",
                        name(&w)
                    ),
                    "Quitar worktree",
                );
                self.removing = Some((w, false, question));
                ctx.request_repaint();
                return true;
            }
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
                format!(
                    "«{}» tiene cambios sin guardar. ¿Quitarlo igualmente y perderlos?",
                    name(&w)
                ),
                "Quitar y perderlos",
            )
            .danger();
            self.removing = Some((w, true, question));
            ctx.request_repaint();
            return;
        }
        git.push(match result {
            Ok(()) => Event::Notice {
                error: false,
                text: "Worktree quitado".into(),
            },
            Err(text) => Event::Notice { error: true, text },
        });
        self.worktrees = branches::worktrees(&top);
    }
}

fn name(w: &Worktree) -> String {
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
/// (pulsada, quitar).
fn row(
    ui: &mut Ui,
    icon: Option<Icon>,
    title: &str,
    detail: &str,
    tag: &str,
    removable: bool,
) -> (bool, bool) {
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
        remove = close.on_hover_text("Quitar este worktree").clicked();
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
    (response.clicked() && !remove, remove)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Alto del contenido tras varios fotogramas con ese texto buscado.
    fn height(ctx: &egui::Context, picker: &mut Picker, query: &str) -> f32 {
        picker.query = query.into();
        let mut height = 0.0;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let mut query = picker.query.clone();
                search_dialog::show(ui.ctx(), "git-picker", "", &mut query, |ui, _, field| {
                    picker.content(ui, field);
                    height = ui.min_rect().height();
                });
            });
            output.textures_delta.clear();
        }
        height
    }

    #[test]
    fn the_list_grows_again_after_clearing_the_search() {
        let branch = |i: usize| Branch {
            name: format!("rama-{i}"),
            current: i == 0,
            remote: false,
            time: 0,
            author: "a".into(),
            hash: "abc".into(),
            subject: "s".into(),
        };
        let mut picker = Picker {
            view: View::Branches,
            query: String::new(),
            branches: (0..6).map(branch).collect(),
            worktrees: Vec::new(),
            focus: true,
            removing: None,
        };
        let ctx = egui::Context::default();
        let full = height(&ctx, &mut picker, "");
        assert!(height(&ctx, &mut picker, "nada-coincide") < full);
        let again = height(&ctx, &mut picker, "");
        assert!((again - full).abs() < 1.0, "antes {full}, después {again}");
    }
}
