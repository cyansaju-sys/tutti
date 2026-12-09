mod notifications;

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, CornerRadius, FontId, Id, Popup, PopupCloseBehavior, Pos2, Rect, RectAlign,
    Sense, Stroke, Ui, pos2, vec2,
};

use crate::i18n::t;
use crate::ui::theme::{ACCENT, BG, DANGER, MUTED, TEXT, WARNING, overlay};
use crate::widgets::features::git::{Git, icon_branch};
use notifications::{Notice, Pick};

pub const HEIGHT: f32 = 28.0;
const TOAST: Duration = Duration::from_secs(5);

/// Lo que el pie le pide a la aplicación.
pub enum Action {
    ToggleProblems,
    Branches,
    Sync,
    Commits,
    News,
}

/// Pie de la ventana: problemas, rama, sincronizar y commits a la izquierda; avisos a la derecha.
#[derive(Default)]
pub struct Footer {
    /// (errores, avisos).
    pub problems: (usize, usize),
    /// Historial de avisos, el más reciente primero.
    notices: Vec<Notice>,
    /// «No molestar»: no saltan sobre la campana.
    silenced: bool,
    toast: Option<Instant>,
}

impl Footer {
    pub fn notify(&mut self, error: bool, text: String) {
        self.notices.insert(0, Notice { error, text });
        self.notices.truncate(30);
        self.toast = (!self.silenced).then(Instant::now);
    }

    pub fn ui(&mut self, ui: &mut Ui, git: &Git) -> Option<Action> {
        let mut action = None;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());

        let font = FontId::proportional(11.0);
        let cy = rect.center().y + 0.5;
        let mut x = rect.left() + 10.0;

        // Problemas: errores y avisos.
        let (errors, warnings) = self.problems;
        let group = Rect::from_min_size(pos2(x, cy - 11.0), vec2(70.0, 22.0));
        let response = ui.interact(group, Id::unique("footer-problems"), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(group, 4.0, overlay(15));
        }
        error_icon(
            ui,
            pos2(x + 12.0, cy),
            if errors > 0 {
                DANGER.get()
            } else {
                MUTED.get()
            },
        );
        ui.painter().text(
            pos2(x + 21.0, cy),
            Align2::LEFT_CENTER,
            errors,
            font.clone(),
            MUTED.get(),
        );
        warning_icon(
            ui,
            pos2(x + 44.0, cy),
            if warnings > 0 {
                WARNING.get()
            } else {
                MUTED.get()
            },
        );
        ui.painter().text(
            pos2(x + 53.0, cy),
            Align2::LEFT_CENTER,
            warnings,
            font.clone(),
            MUTED.get(),
        );
        if response.on_hover_text(t("pb.title")).clicked() {
            action = Some(Action::ToggleProblems);
        }
        x = group.right() + 6.0;

        // Rama (con «*» si hay cambios), sincronizar y el grafo de commits.
        if let Some(status) = git.status() {
            // `corners`: redondeo del resalte. Los de un bloque unido solo lo llevan por fuera y se
            // rellenan de acento; el suelto, con un velo.
            let mut chip = |ui: &mut Ui,
                            id: &str,
                            text: String,
                            icon: u8,
                            tip: &str,
                            corners: Option<CornerRadius>| {
                let label =
                    ui.painter()
                        .layout_no_wrap(text, FontId::proportional(12.0), MUTED.get());
                let width = label.size().x + if label.size().x > 0.0 { 28.0 } else { 22.0 };
                let r = Rect::from_min_size(pos2(x, cy - 11.0), vec2(width, 22.0));
                // El bloque unido no deja hueco entre sus partes.
                x = r.right() + if id == "branch" { 0.0 } else { 4.0 };
                let response = ui.interact(r, Id::unique(("footer", id)), Sense::click());
                let hot = response.hovered();
                let (color, mark) = match (hot, corners) {
                    (true, Some(corners)) => {
                        ui.painter().rect_filled(r, corners, ACCENT.get());
                        (BG.get(), BG.get())
                    }
                    (true, None) => {
                        ui.painter().rect_filled(r, 4.0, overlay(26));
                        (TEXT.get(), TEXT.get())
                    }
                    (false, _) => (MUTED.get(), ACCENT.get()),
                };
                let c = pos2(r.left() + 11.0, cy);
                match icon {
                    0 => icon_branch(ui.painter(), c, mark),
                    1 => sync_icon(ui, c, color),
                    _ => commits_icon(ui, c, color),
                }
                ui.painter().galley_with_override_text_color(
                    pos2(r.left() + 22.0, cy - label.size().y / 2.0),
                    label,
                    color,
                );
                (response.on_hover_text(tip).clicked(), r)
            };
            let dirty = if status.files.is_empty() { "" } else { "*" };
            // El fondo del bloque rama + sincronizar va debajo de ambos.
            let background = ui.painter().add(egui::Shape::Noop);
            let left = CornerRadius {
                nw: 4,
                sw: 4,
                ..CornerRadius::ZERO
            };
            let right = CornerRadius {
                ne: 4,
                se: 4,
                ..CornerRadius::ZERO
            };
            let (clicked, branch) = chip(
                ui,
                "branch",
                format!("{}{dirty}", status.branch),
                0,
                t("title.changeBranch"),
                Some(left),
            );
            if clicked {
                action = Some(Action::Branches);
            }
            let mut pending = Vec::new();
            if status.behind > 0 {
                pending.push(format!("↓{}", status.behind));
            }
            if status.ahead > 0 {
                pending.push(format!("↑{}", status.ahead));
            }
            let tip = git.busy().unwrap_or(t("title.syncBranch"));
            let (clicked, sync) = chip(ui, "sync", pending.join(" "), 1, tip, Some(right));
            if clicked {
                action = Some(Action::Sync);
            }
            let block = branch.union(sync);
            if ui.rect_contains_pointer(block) {
                let fill = egui::epaint::RectShape::filled(block, 4.0, overlay(26));
                ui.painter().set(background, fill);
            }
            let (clicked, _) = chip(
                ui,
                "commits",
                t("title.commits").into(),
                2,
                t("title.commitsTip"),
                None,
            );
            if clicked {
                action = Some(Action::Commits);
            }
        }

        // Campana de avisos.
        let bell = Rect::from_center_size(pos2(rect.right() - 20.0, cy), vec2(22.0, 22.0));
        let response = ui.interact(bell, Id::unique("footer-bell"), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(bell, 4.0, overlay(15));
        }
        bell_icon(
            ui,
            bell.center(),
            if response.hovered() {
                ACCENT.get()
            } else {
                MUTED.get()
            },
        );
        if self.silenced {
            let c = bell.center();
            ui.painter().line_segment(
                [c + vec2(-6.0, -6.0), c + vec2(6.0, 6.0)],
                stroke(MUTED.get()),
            );
        } else if !self.notices.is_empty() {
            ui.painter()
                .circle_filled(bell.right_top() + vec2(-5.0, 6.0), 3.0, ACCENT.get());
        }
        let mut pick = None;
        Popup::from_toggle_button_response(&response)
            .align(RectAlign::TOP_END)
            .gap(6.0)
            .frame(notifications::card())
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                self.toast = None;
                pick = notifications::center(ui, &self.notices, self.silenced);
            });
        match pick {
            Some(Pick::Clear) => self.notices.clear(),
            Some(Pick::News) => {
                Popup::close_id(ui.ctx(), Popup::default_response_id(&response));
                action = Some(Action::News);
            }
            Some(Pick::Silence) => self.silenced = !self.silenced,
            Some(Pick::Hide) => Popup::close_id(ui.ctx(), Popup::default_response_id(&response)),
            Some(Pick::Close(i)) if i < self.notices.len() => {
                self.notices.remove(i);
            }
            Some(Pick::Close(_)) | None => {}
        }
        self.show_toast(ui.ctx());
        action
    }

    /// El último aviso, unos segundos, sobre la campana.
    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(shown) = self.toast else {
            return;
        };
        let Some(notice) = self.notices.first() else {
            return;
        };
        if shown.elapsed() > TOAST {
            self.toast = None;
            return;
        }
        let close = egui::Area::new(Id::unique("toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-10.0, -HEIGHT - 8.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                notifications::card()
                    .show(ui, |ui| {
                        ui.set_width(notifications::WIDTH);
                        notifications::item(ui, notice)
                    })
                    .inner
            })
            .inner;
        if close {
            self.notices.remove(0);
            self.toast = None;
        }
        ctx.request_repaint_after(TOAST);
    }
}

fn sync_icon(ui: &Ui, c: Pos2, color: egui::Color32) {
    let p = ui.painter();
    for side in [-1.0, 1.0] {
        let at = |x: f32, y: f32| c + vec2(x * side, y * side);
        p.add(egui::Shape::line(
            vec![at(-4.5, 0.5), at(-3.5, -3.0), at(0.0, -4.5), at(3.5, -3.0)],
            stroke(color),
        ));
        p.add(egui::Shape::line(
            vec![at(1.0, -2.5), at(3.8, -2.8), at(4.0, -5.5)],
            stroke(color),
        ));
    }
}

fn commits_icon(ui: &Ui, c: Pos2, color: egui::Color32) {
    let p = ui.painter();
    p.circle_stroke(c, 2.5, stroke(color));
    p.line_segment([c + vec2(-6.0, 0.0), c + vec2(-2.5, 0.0)], stroke(color));
    p.line_segment([c + vec2(2.5, 0.0), c + vec2(6.0, 0.0)], stroke(color));
}

fn stroke(color: egui::Color32) -> Stroke {
    Stroke::new(1.2, color)
}

fn error_icon(ui: &Ui, c: Pos2, color: egui::Color32) {
    let p = ui.painter();
    p.circle_stroke(c, 5.5, stroke(color));
    p.line_segment([c + vec2(0.0, -2.5), c + vec2(0.0, 0.5)], stroke(color));
    p.circle_filled(c + vec2(0.0, 2.5), 0.7, color);
}

fn warning_icon(ui: &Ui, c: Pos2, color: egui::Color32) {
    let p = ui.painter();
    let (a, b, d) = (c + vec2(0.0, -5.5), c + vec2(-6.0, 4.5), c + vec2(6.0, 4.5));
    p.add(egui::Shape::closed_line(vec![a, b, d], stroke(color)));
    p.line_segment([c + vec2(0.0, -2.0), c + vec2(0.0, 1.0)], stroke(color));
    p.circle_filled(c + vec2(0.0, 2.8), 0.7, color);
}

fn bell_icon(ui: &Ui, c: Pos2, color: egui::Color32) {
    let p = ui.painter();
    let mut pts: Vec<Pos2> = Vec::new();
    pts.push(c + vec2(-6.0, 4.0));
    pts.push(c + vec2(-4.5, 2.5));
    pts.push(c + vec2(-4.5, -1.5));
    for i in 0..=8 {
        let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / 8.0);
        pts.push(c + vec2(4.5 * a.cos(), -1.5 + 4.5 * a.sin()));
    }
    pts.push(c + vec2(4.5, 2.5));
    pts.push(c + vec2(6.0, 4.0));
    p.add(egui::Shape::closed_line(pts, stroke(color)));
    p.line_segment([c + vec2(-1.5, 6.5), c + vec2(1.5, 6.5)], stroke(color));
}
