//! Grafo de commits de todas las ramas, con sus etiquetas, operaciones y el detalle de cada uno.

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind,
    Ui, UiBuilder, pos2, vec2,
};

use super::{Event, Git, code_color};
use crate::functions::git::history::{self, Changed, Commit, Operation, Row};
use crate::functions::git::{self, ago, branches};
use crate::ui::dialog::{self, Kind as ButtonKind};
use crate::ui::theme::{
    ACCENT, ACCENT_BG, DANGER, LINE, MUTED, OK, SURFACE, TEXT, WARNING, overlay,
};
use crate::widgets::menu;

const COLORS: [(u8, u8, u8); 8] = [
    (0x9b, 0xb3, 0xce),
    (0x7e, 0xe0, 0xa1),
    (0xe2, 0xc0, 0x8d),
    (0xff, 0x8a, 0x9b),
    (0xc7, 0x92, 0xea),
    (0x4c, 0xc9, 0xb0),
    (0xf0, 0xa6, 0x74),
    (0x82, 0xaa, 0xff),
];
const STEP: f32 = 16.0;
const HEIGHT: f32 = 28.0;
const UNCOMMITTED: Color32 = Color32::from_rgb(0x8b, 0x92, 0xa8);

fn color(index: usize) -> Color32 {
    let (r, g, b) = COLORS[index % COLORS.len()];
    Color32::from_rgb(r, g, b)
}

/// Diálogo pendiente de una operación.
enum Ask {
    Name {
        tag: bool,
        commit: Commit,
        name: String,
    },
    Confirm {
        op: Operation,
        commit: Commit,
        title: &'static str,
        text: String,
        danger: bool,
    },
    Reset(Commit),
    Merge {
        commit: Commit,
        target: String,
        no_ff: bool,
        squash: bool,
        no_commit: bool,
    },
}

#[derive(Default)]
pub struct Graph {
    commits: Vec<Commit>,
    rows: Vec<Row>,
    lanes: usize,
    /// Generación de git con la que se leyó.
    generation: Option<u64>,
    selected: Option<String>,
    /// Archivos del commit elegido.
    files: Option<(String, Vec<Changed>)>,
    ask: Option<Ask>,
}

impl Graph {
    pub fn show(&mut self, ui: &mut Ui, git: &mut Git) {
        let Some(status) = git.status().cloned() else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("Esta carpeta no es un repositorio git")
                        .size(12.0)
                        .color(MUTED.get()),
                );
            });
            return;
        };
        if self.generation != Some(git.generation()) {
            self.generation = Some(git.generation());
            self.commits = history::log(&status.top);
            (self.rows, self.lanes) = history::layout(&self.commits);
        }
        if self.commits.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("Este repositorio todavía no tiene commits")
                        .size(12.0)
                        .color(MUTED.get()),
                );
            });
            return;
        }

        let area = ui.available_rect_before_wrap();
        let detail = self
            .selected
            .as_ref()
            .and_then(|h| self.commits.iter().find(|c| &c.hash == h))
            .cloned();
        // A lo ancho, historial y detalle van lado a lado; en estrecho, uno encima del otro.
        let (list, panel) = match &detail {
            None => (area, None),
            Some(_) if area.width() >= 760.0 => {
                let (a, b) = area.split_left_right_at_x(area.center().x);
                (a, Some(b))
            }
            Some(_) => {
                let (a, b) = area.split_top_bottom_at_y(area.top() + area.height() * 0.55);
                (a, Some(b))
            }
        };
        let child = |ui: &mut Ui, rect: Rect| {
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            child
        };
        self.list(&mut child(ui, list), git, &status);
        if let (Some(rect), Some(commit)) = (panel, detail) {
            ui.painter()
                .rect_stroke(rect, 0.0, Stroke::new(1.0, LINE.get()), StrokeKind::Inside);
            self.detail(&mut child(ui, rect.shrink(10.0)), git, &commit);
        }
        ui.allocate_rect(area, Sense::hover());
        self.dialog(ui.ctx(), git);
    }

    fn list(&mut self, ui: &mut Ui, git: &mut Git, status: &git::Status) {
        let changes = status.files.len();
        let head = self.commits.iter().position(Commit::is_head);
        // Con cambios sin commit se añade una fila arriba.
        let extra = usize::from(changes > 0 && head.is_some());
        let total = self.rows.len() + extra;
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("git-graph")
            .auto_shrink([false, false])
            .show_rows(ui, HEIGHT, total, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
                    let rect = rect.shrink2(vec2(8.0, 0.0));
                    if i < extra {
                        let lane = head.map_or(0, |h| self.rows[h].lane);
                        if response.hovered() {
                            ui.painter().rect_filled(rect, 5.0, ACCENT_BG.get());
                        }
                        let c = pos2(
                            rect.left() + lane as f32 * STEP + STEP / 2.0,
                            rect.center().y,
                        );
                        ui.painter()
                            .circle_stroke(c, 4.5, Stroke::new(1.8, UNCOMMITTED));
                        ui.painter().text(
                            pos2(
                                rect.left() + self.lanes as f32 * STEP + 8.0,
                                rect.center().y,
                            ),
                            Align2::LEFT_CENTER,
                            format!("Cambios sin commit ({changes})"),
                            FontId::proportional(12.0),
                            MUTED.get(),
                        );
                        continue;
                    }
                    self.row(ui, git, status, i - extra, rect, response);
                }
            });
        if self.commits.len() >= history::LIMIT {
            ui.label(
                RichText::new(format!(
                    "Se muestran los últimos {} commits",
                    history::LIMIT
                ))
                .size(11.0)
                .color(MUTED.get()),
            );
        }
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        git: &mut Git,
        status: &git::Status,
        index: usize,
        rect: Rect,
        response: egui::Response,
    ) {
        let commit = &self.commits[index];
        let selected = self.selected.as_ref() == Some(&commit.hash);
        if selected || response.hovered() {
            ui.painter().rect_filled(rect, 5.0, ACCENT_BG.get());
        }
        lines(ui, rect, &self.rows[index], commit);

        // Columnas de la derecha: hash, cuándo y autor, según el sitio.
        let mut right = rect.right() - 6.0;
        let mut column = |ui: &Ui, text: &str, width: f32, font: FontId, min: f32| {
            if rect.width() < min {
                return;
            }
            let clip =
                Rect::from_min_max(pos2(right - width, rect.top()), pos2(right, rect.bottom()));
            ui.painter_at(clip).text(
                clip.right_center(),
                Align2::RIGHT_CENTER,
                text,
                font,
                MUTED.get(),
            );
            right -= width + 8.0;
        };
        column(ui, commit.short(), 52.0, FontId::monospace(11.0), 460.0);
        column(
            ui,
            &ago(commit.time),
            76.0,
            FontId::proportional(11.0),
            380.0,
        );
        column(ui, &commit.author, 100.0, FontId::proportional(11.0), 620.0);

        let mut x = rect.left() + self.lanes as f32 * STEP + 8.0;
        let area = Rect::from_min_max(pos2(x, rect.top()), pos2(right.max(x), rect.bottom()));
        let painter = ui.painter_at(area);
        for badge in badges(&commit.refs) {
            let (text, fill) = match badge.kind {
                Kind::Head => (ACCENT.get(), ACCENT.get().gamma_multiply(0.25)),
                Kind::Branch => (OK.get(), OK.get().gamma_multiply(0.15)),
                Kind::Remote => (MUTED.get(), overlay(18)),
                Kind::Tag => (WARNING.get(), WARNING.get().gamma_multiply(0.15)),
            };
            let mut label = badge.label.clone();
            if let Some(remote) = &badge.remote {
                label = format!("{label} | {remote}");
            }
            let g = painter.layout_no_wrap(label, FontId::proportional(10.0), text);
            let r = Rect::from_min_size(
                pos2(x, rect.center().y - 8.0),
                vec2(g.size().x + 10.0, 16.0),
            );
            painter.rect_filled(r, 4.0, fill);
            if badge.kind == Kind::Head {
                painter.rect_stroke(r, 4.0, Stroke::new(1.0, ACCENT.get()), StrokeKind::Inside);
            }
            painter.galley(r.center() - g.size() / 2.0, g, text);
            x = r.right() + 5.0;
        }
        // Los merges se ven atenuados.
        let merge = commit.parents.len() > 1 || commit.subject.starts_with("Merge");
        painter.text(
            pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            &commit.subject,
            FontId::proportional(12.0),
            if merge {
                TEXT.get().gamma_multiply(0.5)
            } else {
                TEXT.get()
            },
        );

        let tip = format!(
            "{}\n{} · {}\nClic: ver los cambios · clic derecho: más acciones",
            commit.hash,
            commit.author,
            ago(commit.time)
        );
        let commit = commit.clone();
        if response.clicked() {
            self.selected = (!selected).then(|| commit.hash.clone());
        }
        let ctx = ui.ctx().clone();
        response.on_hover_text(tip).context_menu(|ui| {
            ui.set_width(290.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            self.menu(ui, &ctx, git, &status.branch, &commit);
        });
    }

    fn menu(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        git: &mut Git,
        current: &str,
        commit: &Commit,
    ) {
        let item = |ui: &mut Ui, text: &str| menu::item(ui, text, None, true).clicked();
        if item(ui, "Añadir etiqueta…") {
            self.ask = Some(Ask::Name {
                tag: true,
                commit: commit.clone(),
                name: String::new(),
            });
        }
        if item(ui, "Crear rama aquí…") {
            self.ask = Some(Ask::Name {
                tag: false,
                commit: commit.clone(),
                name: String::new(),
            });
        }
        menu::separator(ui);
        let all = badges(&commit.refs);
        let local: Vec<&str> = all
            .iter()
            .filter(|b| matches!(b.kind, Kind::Head | Kind::Branch) && b.label != "HEAD")
            .map(|b| b.label.as_str())
            .collect();
        // Ramas remotas aquí que aún no tienen copia local.
        let remote: Vec<&str> = all
            .iter()
            .filter(|b| b.kind == Kind::Remote)
            .map(|b| b.label.as_str())
            .collect();
        let mut switches = 0;
        for name in local.iter().filter(|n| **n != current) {
            switches += 1;
            if item(ui, &format!("Cambiar a la rama {name}")) {
                let name = (*name).to_owned();
                git.run(ctx, "Cambiando de rama…", None, move |top| {
                    branches::checkout(top, &name, false)
                });
            }
        }
        for name in &remote {
            switches += 1;
            if item(ui, &format!("Cambiar a {name} (crea la local)")) {
                let name = (*name).to_owned();
                git.run(ctx, "Cambiando de rama…", None, move |top| {
                    branches::checkout(top, &name, true)
                });
            }
        }
        let hash = commit.short().to_owned();
        let confirm = |op, title, text, danger| {
            Some(Ask::Confirm {
                op,
                commit: commit.clone(),
                title,
                text,
                danger,
            })
        };
        if switches == 0 && item(ui, "Checkout de este commit…") {
            self.ask = confirm(
                Operation::Checkout,
                "Checkout de un commit",
                format!(
                    "Te pondrás en {hash} sin rama (HEAD separado). Para conservar lo que hagas, crea una rama antes de hacer commits."
                ),
                false,
            );
        }
        menu::separator(ui);
        if item(ui, "Cherry-pick…") {
            self.ask = confirm(
                Operation::CherryPick,
                "Cherry-pick",
                format!("Se aplicarán los cambios de {hash} como un commit nuevo en «{current}»."),
                false,
            );
        }
        if item(ui, "Revertir…") {
            self.ask = confirm(
                Operation::Revert,
                "Revertir",
                format!(
                    "Se creará un commit nuevo en «{current}» que deshace los cambios de {hash}."
                ),
                false,
            );
        }
        if item(ui, "Unir a la rama actual…") {
            let target = local
                .iter()
                .find(|n| **n != current)
                .or(remote.first())
                .map_or_else(|| hash.clone(), |n| (*n).to_owned());
            self.ask = Some(Ask::Merge {
                commit: commit.clone(),
                target,
                no_ff: true,
                squash: false,
                no_commit: false,
            });
        }
        if item(ui, "Rebase de la rama actual sobre este commit…") {
            self.ask = confirm(
                Operation::Rebase,
                "Rebase",
                format!(
                    "Los commits de «{current}» se volverán a aplicar encima de {hash}. Cambia su historial."
                ),
                true,
            );
        }
        if item(ui, "Reset de la rama actual a este commit…") {
            self.ask = Some(Ask::Reset(commit.clone()));
        }
        menu::separator(ui);
        if item(ui, "Copiar hash") {
            ui.ctx().copy_text(commit.hash.clone());
        }
        if item(ui, "Copiar mensaje") {
            ui.ctx().copy_text(commit.subject.clone());
        }
    }

    fn dialog(&mut self, ctx: &egui::Context, git: &mut Git) {
        let Some(ask) = &mut self.ask else {
            return;
        };
        let mut chosen: Option<(Operation, Commit)> = None;
        let mut cancel = false;
        let (width, title) = match ask {
            Ask::Name { tag: true, .. } => (400.0, "Añadir etiqueta"),
            Ask::Name { .. } => (400.0, "Crear rama"),
            Ask::Confirm { title, .. } => (440.0, *title),
            Ask::Reset(_) => (460.0, "Reset de la rama actual"),
            Ask::Merge { .. } => (480.0, "Unir (merge)"),
        };
        let cancel_button =
            |ui: &mut Ui| dialog::button(ui, "Cancelar", ButtonKind::Ghost, true).clicked();
        let closed = dialog::show(ctx, "git-ask", width, Some(title), |ui| match ask {
            Ask::Name { tag, commit, name } => {
                dialog::text(
                    ui,
                    format!("En el commit {} · {}", commit.short(), commit.subject),
                );
                let hint = if *tag {
                    "Nombre de la etiqueta"
                } else {
                    "Nombre de la rama"
                };
                let input = dialog::field(ui, name, hint);
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.memory(|m| m.focused().is_none()) {
                    input.request_focus();
                }
                let valid = branches::valid_name(name);
                dialog::actions(ui, |ui| {
                    let create = dialog::button(ui, "Crear", ButtonKind::Primary, valid).clicked();
                    if (create || enter) && valid {
                        let op = if *tag {
                            Operation::Tag(name.clone())
                        } else {
                            Operation::Branch(name.clone())
                        };
                        chosen = Some((op, commit.clone()));
                    }
                    cancel = cancel_button(ui);
                });
            }
            Ask::Confirm {
                op,
                commit,
                text,
                danger,
                ..
            } => {
                dialog::text(ui, text.as_str());
                dialog::actions(ui, |ui| {
                    let kind = if *danger {
                        ButtonKind::Danger
                    } else {
                        ButtonKind::Primary
                    };
                    let accept = dialog::button(ui, "Aceptar", kind, true);
                    if ui.memory(|m| m.focused().is_none()) {
                        accept.request_focus();
                    }
                    if accept.clicked() {
                        chosen = Some((op.clone(), commit.clone()));
                    }
                    cancel = cancel_button(ui);
                });
            }
            Ask::Reset(commit) => {
                dialog::text(
                    ui,
                    format!(
                        "La rama se moverá a {} · {}. Elige qué pasa con los cambios:",
                        commit.short(),
                        commit.subject
                    ),
                );
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (name, note, op) in [
                        (
                            "Suave",
                            "conserva los cambios preparados",
                            Operation::ResetSoft,
                        ),
                        (
                            "Mixto",
                            "conserva los cambios sin preparar",
                            Operation::ResetMixed,
                        ),
                        (
                            "Duro",
                            "descarta todos los cambios sin guardar",
                            Operation::ResetHard,
                        ),
                    ] {
                        let danger = op == Operation::ResetHard;
                        if dialog::option(ui, name, note, danger) {
                            chosen = Some((op, commit.clone()));
                        }
                    }
                });
                dialog::actions(ui, |ui| cancel = cancel_button(ui));
            }
            Ask::Merge {
                commit,
                target,
                no_ff,
                squash,
                no_commit,
            } => {
                dialog::text(
                    ui,
                    format!("¿Seguro que quieres unir {target} a la rama actual?"),
                );
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let plain = !*squash;
                    let label = |t: &str| RichText::new(t).size(12.0).color(TEXT.get());
                    ui.add_enabled(
                        plain,
                        egui::Checkbox::new(
                            no_ff,
                            label("Crear un commit nuevo aunque se pueda avanzar (fast-forward)"),
                        ),
                    );
                    ui.checkbox(squash, label("Juntar los commits en uno (squash)"));
                    ui.add_enabled(
                        plain,
                        egui::Checkbox::new(no_commit, label("No hacer commit")),
                    );
                });
                dialog::actions(ui, |ui| {
                    let accept = dialog::button(ui, "Sí, unir", ButtonKind::Primary, true);
                    if ui.memory(|m| m.focused().is_none()) {
                        accept.request_focus();
                    }
                    if accept.clicked() {
                        let op = Operation::Merge {
                            no_ff: *no_ff,
                            squash: *squash,
                            no_commit: *no_commit,
                        };
                        chosen = Some((op, commit.clone()));
                    }
                    cancel = cancel_button(ui);
                });
            }
        });
        if let Some((op, commit)) = chosen {
            self.ask = None;
            git.run(ctx, "Ejecutando…", Some("Operación hecha"), move |top| {
                history::operate(top, &op, &commit)
            });
        } else if cancel || closed {
            self.ask = None;
        }
    }

    /// Datos del commit y los archivos que cambió (en un merge, lo que trajo la rama unida).
    fn detail(&mut self, ui: &mut Ui, git: &mut Git, commit: &Commit) {
        let Some(top) = git.top() else {
            return;
        };
        if self.files.as_ref().is_none_or(|(h, _)| h != &commit.hash) {
            self.files = Some((commit.hash.clone(), history::changed(&top, commit)));
        }
        let files = self.files.as_ref().map_or(&[][..], |(_, f)| f);
        ui.horizontal(|ui| {
            if ui.small_button("×").on_hover_text("Cerrar").clicked() {
                self.selected = None;
            }
            ui.add(
                egui::Label::new(RichText::new(&commit.subject).size(12.5).color(TEXT.get()))
                    .wrap(),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let small = |t: String| RichText::new(t).size(11.0).color(MUTED.get());
            if ui
                .add(egui::Button::new(small(commit.short().to_owned()).monospace()).small())
                .on_hover_text("Copiar el hash completo")
                .clicked()
            {
                ui.ctx().copy_text(commit.hash.clone());
            }
            ui.label(small(format!("{} · {}", commit.author, ago(commit.time))));
            if commit.parents.len() > 1 {
                ui.label(small("· merge".into()));
            }
        });
        let added: usize = files.iter().map(|f| f.added).sum();
        let deleted: usize = files.iter().map(|f| f.deleted).sum();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("archivos cambiados · {}", files.len()))
                    .size(10.0)
                    .color(MUTED.get()),
            );
            ui.label(
                RichText::new(format!("+{added}"))
                    .size(10.0)
                    .color(OK.get()),
            );
            ui.label(
                RichText::new(format!("−{deleted}"))
                    .size(10.0)
                    .color(DANGER.get()),
            );
        });
        let mut open = None;
        ScrollArea::vertical()
            .id_salt("git-detail")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for f in files {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4.0, ACCENT_BG.get());
                    }
                    let y = rect.center().y;
                    ui.painter().text(
                        pos2(rect.left() + 8.0, y),
                        Align2::CENTER_CENTER,
                        f.status,
                        FontId::proportional(10.0),
                        code_color(f.status),
                    );
                    let deleted = ui.painter().text(
                        pos2(rect.right() - 4.0, y),
                        Align2::RIGHT_CENTER,
                        format!("−{}", f.deleted),
                        FontId::proportional(11.0),
                        DANGER.get(),
                    );
                    let added = ui.painter().text(
                        pos2(deleted.left() - 6.0, y),
                        Align2::RIGHT_CENTER,
                        format!("+{}", f.added),
                        FontId::proportional(11.0),
                        OK.get(),
                    );
                    let clip = Rect::from_min_max(
                        pos2(rect.left() + 20.0, rect.top()),
                        pos2(added.left() - 8.0, rect.bottom()),
                    );
                    ui.painter_at(clip).text(
                        clip.left_center(),
                        Align2::LEFT_CENTER,
                        &f.path,
                        FontId::proportional(12.0),
                        TEXT.get(),
                    );
                    if response.on_hover_text(&f.path).clicked() {
                        open = Some(f.path.clone());
                    }
                }
            });
        if let Some(path) = open {
            let parent = commit.parents.first();
            let before = parent.and_then(|p| git::show(&top, p, &path));
            let after = git::show(&top, &commit.hash, &path);
            let label = match parent {
                Some(p) => format!("{} → {}", p.get(..7).unwrap_or(p), commit.short()),
                None => format!("Commit inicial {}", commit.short()),
            };
            git.push(Event::OpenDiff {
                path: top.join(path),
                label,
                before: before.unwrap_or_default(),
                after: after.unwrap_or_default(),
            });
        }
    }
}

/// Las líneas de la fila y el punto del commit.
fn lines(ui: &Ui, rect: Rect, row: &Row, commit: &Commit) {
    let p = ui.painter();
    let x = |lane: usize| rect.left() + lane as f32 * STEP + STEP / 2.0;
    let (top, mid, bottom) = (rect.top(), rect.center().y, rect.bottom());
    let stroke = |c| Stroke::new(1.6, color(c));
    let curve = |from: egui::Pos2, to: egui::Pos2, c: usize| {
        let half = (from.y + to.y) / 2.0;
        p.add(Shape::CubicBezier(
            egui::epaint::CubicBezierShape::from_points_stroke(
                [from, pos2(from.x, half), pos2(to.x, half), to],
                false,
                Color32::TRANSPARENT,
                stroke(c),
            ),
        ));
    };
    for e in &row.through {
        p.line_segment(
            [pos2(x(e.lane), top), pos2(x(e.lane), bottom)],
            stroke(e.color),
        );
    }
    if row.incoming {
        p.line_segment(
            [pos2(x(row.lane), top), pos2(x(row.lane), mid)],
            stroke(row.color),
        );
    }
    for e in &row.merges {
        curve(pos2(x(e.lane), top), pos2(x(row.lane), mid), e.color);
    }
    for e in &row.parents {
        curve(pos2(x(row.lane), mid), pos2(x(e.lane), bottom), e.color);
    }
    let center = pos2(x(row.lane), mid);
    if commit.is_head() {
        p.circle_stroke(center, 7.0, Stroke::new(1.4, color(row.color)));
    }
    if commit.parents.len() > 1 {
        p.circle(center, 3.5, SURFACE.get(), stroke(row.color));
    } else {
        p.circle(center, 4.5, color(row.color), stroke(row.color));
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Head,
    Branch,
    Remote,
    Tag,
}

struct Badge {
    label: String,
    kind: Kind,
    /// Remoto que tiene la misma rama aquí.
    remote: Option<String>,
}

/// La rama local y su copia remota van en una sola etiqueta; la actual se resalta.
fn badges(refs: &[String]) -> Vec<Badge> {
    let head = refs.iter().find_map(|r| r.strip_prefix("HEAD -> "));
    let plain: Vec<&str> = refs
        .iter()
        .map(String::as_str)
        .filter(|r| !r.starts_with("HEAD") && !r.starts_with("tag: ") && !r.ends_with("/HEAD"))
        .collect();
    let locals = head
        .into_iter()
        .chain(plain.iter().copied().filter(|r| !r.contains('/')));
    let mut used = Vec::new();
    let mut out: Vec<Badge> = locals
        .map(|name| {
            let twin = plain
                .iter()
                .find(|r| r.split_once('/').is_some_and(|(_, b)| b == name));
            used.extend(twin.copied());
            Badge {
                label: name.to_owned(),
                kind: if head == Some(name) {
                    Kind::Head
                } else {
                    Kind::Branch
                },
                remote: twin.and_then(|t| t.split_once('/').map(|(r, _)| r.to_owned())),
            }
        })
        .collect();
    let badge = |label: &str, kind| Badge {
        label: label.to_owned(),
        kind,
        remote: None,
    };
    out.extend(
        plain
            .iter()
            .filter(|r| r.contains('/') && !used.contains(r))
            .map(|r| badge(r, Kind::Remote)),
    );
    if refs.iter().any(|r| r == "HEAD") {
        out.insert(0, badge("HEAD", Kind::Head));
    }
    out.extend(
        refs.iter()
            .filter_map(|r| r.strip_prefix("tag: "))
            .map(|r| badge(r, Kind::Tag)),
    );
    out
}
