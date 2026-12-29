//! Grafo de commits de todas las ramas, con sus etiquetas, operaciones y el detalle de cada uno.

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind,
    Ui, UiBuilder, pos2, vec2,
};

use super::{Event, Git, code_color};
use crate::functions::git::history::{self, Changed, Commit, Operation, Row};
use crate::functions::git::{self, ago, branches};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind as ButtonKind};
use crate::ui::theme::{ACCENT_BG, DANGER, LINE, MUTED, OK, SURFACE, TEXT};
use crate::widgets::layout::menu;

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
pub(super) const STEP: f32 = 16.0;
const HEIGHT: f32 = 28.0;
const UNCOMMITTED: Color32 = Color32::from_rgb(0x8b, 0x92, 0xa8);

pub(super) fn color(index: usize) -> Color32 {
    let (r, g, b) = COLORS[index % COLORS.len()];
    // Los tonos pastel se pierden sobre un fondo claro: allí se oscurecen.
    let shade = |v: u8| {
        if crate::ui::theme::is_light() {
            (f32::from(v) * 0.68) as u8
        } else {
            v
        }
    };
    Color32::from_rgb(shade(r), shade(g), shade(b))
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
    log: history::Log,
    selected: Option<String>,
    /// Archivos del commit elegido.
    files: Option<(String, Vec<Changed>)>,
    ask: Option<Ask>,
}

impl Graph {
    pub fn show(&mut self, ui: &mut Ui, git: &mut Git) {
        let Some(status) = git.status().cloned() else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(t("git.noRepo")).size(12.0).color(MUTED.get()));
            });
            return;
        };
        let ctx = ui.ctx().clone();
        self.log
            .refresh(&status.top, git.generation(), move || ctx.request_repaint());
        if self.log.commits.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new(t("gg.noCommits"))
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
            .and_then(|h| self.log.commits.iter().find(|c| &c.hash == h))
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
        let head = self.log.commits.iter().position(Commit::is_head);
        // Con cambios sin commit se añade una fila arriba.
        let extra = usize::from(changes > 0 && head.is_some());
        let total = self.log.rows.len() + extra;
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
                        let lane = head.map_or(0, |h| self.log.rows[h].lane);
                        if response.hovered() {
                            ui.painter().rect_filled(rect, 5.0, ACCENT_BG.get());
                        }
                        let c = pos2(
                            rect.left() + lane as f32 * STEP + STEP / 2.0,
                            rect.center().y,
                        );
                        uncommitted_dot(ui, c, (head == Some(0)).then_some(rect.bottom()));
                        ui.painter().text(
                            pos2(
                                rect.left() + self.log.lanes as f32 * STEP + 8.0,
                                rect.center().y,
                            ),
                            Align2::LEFT_CENTER,
                            tv("gg.uncommitted", &[("n", &changes.to_string())]),
                            FontId::proportional(12.0),
                            TEXT.get(),
                        );
                        continue;
                    }
                    self.row(ui, git, status, i - extra, rect, response);
                    // El hilo que baja desde los cambios sin commit hasta el commit en el que se está.
                    if extra == 1 && i == 1 && head == Some(0) {
                        let x = rect.left() + self.log.rows[0].lane as f32 * STEP + STEP / 2.0;
                        uncommitted_thread(ui, x, rect.top(), rect.center().y - 7.0);
                    }
                }
            });
        if self.log.commits.len() >= history::LIMIT {
            ui.label(
                RichText::new(tv("gg.lastN", &[("n", &history::LIMIT.to_string())]))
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
        let commit = &self.log.commits[index];
        let selected = self.selected.as_ref() == Some(&commit.hash);
        if selected || response.hovered() {
            ui.painter().rect_filled(rect, 5.0, ACCENT_BG.get());
        }
        lines(ui, rect, &self.log.rows[index], commit);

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

        let mut x = rect.left() + self.log.lanes as f32 * STEP + 8.0;
        let area = Rect::from_min_max(pos2(x, rect.top()), pos2(right.max(x), rect.bottom()));
        let painter = ui.painter_at(area);
        let pointer = response.hover_pos().filter(|p| area.contains(*p));
        // Rama bajo el puntero a la que se puede cambiar, y si es remota.
        let mut target: Option<(String, bool)> = None;
        let lane = color(self.log.rows[index].color);
        for badge in badges(&commit.refs) {
            let r = chip(&painter, pos2(x, rect.center().y), &badge, lane);
            let switchable = matches!(badge.kind, Kind::Branch | Kind::Remote)
                && !badge.label.ends_with("/HEAD");
            if switchable && pointer.is_some_and(|p| r.contains(p)) {
                target = Some((badge.label, badge.kind == Kind::Remote));
            }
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

        let tip = match &target {
            Some((name, false)) => tv("gg.switchBranchTip", &[("name", name)]),
            Some((name, true)) => tv("gg.switchRemoteTip", &[("name", name)]),
            None => tv(
                "gg.rowTip",
                &[
                    ("hash", &commit.hash),
                    ("author", &commit.author),
                    ("date", &ago(commit.time)),
                ],
            ),
        };
        let commit = commit.clone();
        if response.clicked() {
            // Sobre una rama no se cierra el detalle: el doble clic lo abriría y cerraría.
            self.selected = (!selected || target.is_some()).then(|| commit.hash.clone());
        }
        let ctx = ui.ctx().clone();
        let double = response.double_clicked();
        if let Some((name, remote)) = target {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if double {
                git.run(&ctx, t("br.switching"), None, move |top| {
                    branches::checkout(top, &name, remote)
                });
            }
        }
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
        if item(ui, t("gg.addTag")) {
            self.ask = Some(Ask::Name {
                tag: true,
                commit: commit.clone(),
                name: String::new(),
            });
        }
        if item(ui, t("gg.createBranchHere")) {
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
            // `origin/HEAD` solo señala la rama por defecto: no es una rama a la que cambiar.
            .filter(|b| b.kind == Kind::Remote && !b.label.ends_with("/HEAD"))
            .map(|b| b.label.as_str())
            .collect();
        let mut switches = 0;
        for name in local.iter().filter(|n| **n != current) {
            switches += 1;
            if item(ui, &tv("gg.switchBranch", &[("name", name)])) {
                let name = (*name).to_owned();
                git.run(ctx, t("br.switching"), None, move |top| {
                    branches::checkout(top, &name, false)
                });
            }
        }
        for name in &remote {
            switches += 1;
            if item(ui, &tv("gg.switchRemote", &[("name", name)])) {
                let name = (*name).to_owned();
                git.run(ctx, t("br.switching"), None, move |top| {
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
        if switches == 0 && item(ui, t("gg.checkoutItem")) {
            self.ask = confirm(
                Operation::Checkout,
                t("gg.checkoutTitle"),
                tv("gg.checkoutText", &[("hash", &hash)]),
                false,
            );
        }
        menu::separator(ui);
        if item(ui, "Cherry-pick…") {
            self.ask = confirm(
                Operation::CherryPick,
                "Cherry-pick",
                tv("gg.cherryText", &[("hash", &hash), ("branch", current)]),
                false,
            );
        }
        if item(ui, t("gg.revert")) {
            self.ask = confirm(
                Operation::Revert,
                t("gg.revertTitle"),
                tv("gg.revertText", &[("hash", &hash), ("branch", current)]),
                false,
            );
        }
        if item(ui, t("gg.mergeItem")) {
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
        if item(ui, t("gg.rebaseItem")) {
            self.ask = confirm(
                Operation::Rebase,
                "Rebase",
                tv("gg.rebaseText", &[("hash", &hash), ("branch", current)]),
                true,
            );
        }
        if item(ui, t("gg.resetItem")) {
            self.ask = Some(Ask::Reset(commit.clone()));
        }
        menu::separator(ui);
        if item(ui, t("gg.copyHash")) {
            ui.ctx().copy_text(commit.hash.clone());
        }
        if item(ui, t("gg.copyMessage")) {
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
            Ask::Name { tag: true, .. } => (400.0, t("gg.addTagTitle")),
            Ask::Name { .. } => (400.0, t("gg.createBranchTitle")),
            Ask::Confirm { title, .. } => (440.0, *title),
            Ask::Reset(_) => (460.0, t("gg.resetTitle")),
            Ask::Merge { .. } => (480.0, t("gg.mergeTitle")),
        };
        let cancel_button =
            |ui: &mut Ui| dialog::button(ui, t("dlg.cancel"), ButtonKind::Ghost, true).clicked();
        let closed = dialog::show(ctx, "git-ask", width, Some(title), |ui| match ask {
            Ask::Name { tag, commit, name } => {
                dialog::text(
                    ui,
                    tv(
                        "gg.atCommit",
                        &[("hash", commit.short()), ("subject", &commit.subject)],
                    ),
                );
                let hint = if *tag {
                    t("gg.namePlaceholderTag")
                } else {
                    t("gg.namePlaceholderBranch")
                };
                let input = dialog::field(ui, name, hint);
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.memory(|m| m.focused().is_none()) {
                    input.request_focus();
                }
                let valid = branches::valid_name(name);
                dialog::actions(ui, |ui| {
                    let create =
                        dialog::button(ui, t("gg.create"), ButtonKind::Primary, valid).clicked();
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
                    let accept = dialog::button(ui, t("gg.accept"), kind, true);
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
                    tv(
                        "gg.resetBody",
                        &[("hash", commit.short()), ("subject", &commit.subject)],
                    ),
                );
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (name, note, op) in [
                        (
                            t("gg.soft"),
                            t("gg.softNote").trim_start_matches(" · "),
                            Operation::ResetSoft,
                        ),
                        (
                            t("gg.mixed"),
                            t("gg.mixedNote").trim_start_matches(" · "),
                            Operation::ResetMixed,
                        ),
                        (
                            t("gg.hard"),
                            t("gg.hardNote").trim_start_matches(" · "),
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
                dialog::text(ui, tv("git.mergeBody", &[("target", target.as_str())]));
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let plain = !*squash;
                    let label = |t: &str| RichText::new(t).size(12.0).color(TEXT.get());
                    ui.add_enabled(plain, egui::Checkbox::new(no_ff, label(t("gg.noff"))));
                    ui.checkbox(squash, label(t("gg.squash")));
                    ui.add_enabled(
                        plain,
                        egui::Checkbox::new(no_commit, label(t("gg.nocommit"))),
                    );
                });
                dialog::actions(ui, |ui| {
                    let accept = dialog::button(ui, t("gg.yesMerge"), ButtonKind::Primary, true);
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
            git.run(ctx, t("git.running"), Some(t("git.opDone")), move |top| {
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
            if ui.small_button("×").on_hover_text(t("gg.close")).clicked() {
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
                .on_hover_text(t("gg.copyFull"))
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
                RichText::new(format!("{} · {}", t("gg.changedFiles"), files.len()))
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
                None => tv("gg.initial", &[("hash", commit.short())]),
            };
            git.push(Event::OpenDiff {
                path: top.join(path),
                label,
                before: before.unwrap_or_default(),
                after: after.unwrap_or_default(),
                source: None,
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

/// El punto hueco de los cambios sin commit y, si el commit actual va justo debajo, el hilo que
/// los une.
pub(super) fn uncommitted_dot(ui: &Ui, center: egui::Pos2, down_to: Option<f32>) {
    ui.painter()
        .circle_stroke(center, 4.5, Stroke::new(1.8, UNCOMMITTED));
    if let Some(bottom) = down_to {
        uncommitted_thread(ui, center.x, center.y + 4.5, bottom);
    }
}

pub(super) fn uncommitted_thread(ui: &Ui, x: f32, from: f32, to: f32) {
    ui.painter()
        .line_segment([pos2(x, from), pos2(x, to)], Stroke::new(1.6, UNCOMMITTED));
}

/// Una etiqueta de rama o tag: un cuadro del color de su carril con el icono, el nombre y, si la
/// copia remota está en el mismo commit, su remoto. `at` es su borde izquierdo, a media altura.
pub(super) fn chip(painter: &egui::Painter, at: egui::Pos2, badge: &Badge, lane: Color32) -> Rect {
    const ICON: f32 = 17.0;
    let font = FontId::proportional(10.0);
    let name = painter.layout_no_wrap(badge.label.clone(), font.clone(), TEXT.get());
    let remote = badge.remote.as_ref().map(|remote| {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            remote,
            0.0,
            egui::TextFormat {
                font_id: font,
                color: MUTED.get(),
                italics: true,
                ..Default::default()
            },
        );
        painter.layout_job(job)
    });
    let width = ICON + name.size().x + 12.0 + remote.as_ref().map_or(0.0, |g| g.size().x + 11.0);
    let r = Rect::from_min_size(pos2(at.x, at.y - 8.0), vec2(width, 16.0));
    painter.rect_filled(r, 4.0, lane.gamma_multiply(0.14));
    let square = Rect::from_min_size(r.min, vec2(ICON, r.height()));
    let corners = egui::CornerRadius {
        nw: 4,
        sw: 4,
        ne: 0,
        se: 0,
    };
    painter.rect_filled(square, corners, lane);
    icon(painter, square.center(), badge.kind == Kind::Tag);
    let strength = if badge.kind == Kind::Head { 1.0 } else { 0.55 };
    let border = Stroke::new(1.0, lane.gamma_multiply(strength));
    painter.rect_stroke(r, 4.0, border, StrokeKind::Inside);

    let mut x = square.right() + 6.0;
    let y = r.center().y - name.size().y / 2.0;
    // La rama en la que se está va más gruesa: se dibuja dos veces.
    if badge.kind == Kind::Head {
        painter.galley(pos2(x + 0.4, y), name.clone(), TEXT.get());
    }
    painter.galley(pos2(x, y), name.clone(), TEXT.get());
    x += name.size().x + 5.0;
    if let Some(remote) = remote {
        painter.vline(x, r.y_range(), border);
        painter.galley(pos2(x + 6.0, y), remote, MUTED.get());
    }
    r
}

/// El icono de una rama o de un tag, en el color del fondo para que se lea sobre el del carril.
fn icon(painter: &egui::Painter, c: egui::Pos2, tag: bool) {
    let ink = SURFACE.get();
    let s = Stroke::new(1.2, ink);
    if tag {
        let points = [
            (-4.5, -4.5),
            (0.5, -4.5),
            (5.0, 0.0),
            (0.0, 5.0),
            (-4.5, 0.5),
        ];
        let points = points.map(|(x, y)| c + vec2(x, y)).to_vec();
        painter.add(Shape::closed_line(points, s));
        painter.circle_filled(c + vec2(-2.0, -2.0), 1.1, ink);
        return;
    }
    painter.line_segment([c + vec2(-2.5, -3.0), c + vec2(-2.5, 3.0)], s);
    painter.line_segment([c + vec2(3.0, -2.0), c + vec2(-2.5, 2.0)], s);
    for at in [vec2(-2.5, -4.0), vec2(-2.5, 4.0), vec2(3.0, -3.0)] {
        painter.circle_filled(c + at, 1.6, ink);
    }
}

#[derive(PartialEq, Clone, Copy)]
pub(super) enum Kind {
    Head,
    Branch,
    Remote,
    Tag,
}

pub(super) struct Badge {
    pub label: String,
    pub kind: Kind,
    /// Remoto que tiene la misma rama aquí.
    pub remote: Option<String>,
}

/// La rama local y su copia remota van en una sola etiqueta; la actual se resalta.
pub(super) fn badges(refs: &[String]) -> Vec<Badge> {
    let head = refs.iter().find_map(|r| r.strip_prefix("HEAD -> "));
    let plain: Vec<&str> = refs
        .iter()
        .map(String::as_str)
        .filter(|r| !r.starts_with("HEAD") && !r.starts_with("tag: "))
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
