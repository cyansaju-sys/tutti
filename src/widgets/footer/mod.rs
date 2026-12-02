use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::ui::theme::{ACCENT, DANGER, LINE, MUTED, TEXT, overlay};

pub const HEIGHT: f32 = 24.0;

/// Pie de la ventana: contador de problemas y rama a la izquierda, campana de avisos a la derecha.
#[derive(Default)]
pub struct Footer {
    branch: Option<String>,
    branch_root: Option<PathBuf>,
    checked_at: f64,
    /// (errores, avisos): por ahora no hay nada que los genere.
    pub problems: (usize, usize),
    pub notices: usize,
}

impl Footer {
    /// Rama actual leyendo `.git/HEAD`; se refresca cada par de segundos.
    fn refresh_branch(&mut self, now: f64, root: Option<&Path>) {
        let changed = self.branch_root.as_deref() != root;
        if !changed && now - self.checked_at < 2.0 {
            return;
        }
        self.checked_at = now;
        self.branch_root = root.map(Path::to_path_buf);
        self.branch = root.and_then(|r| {
            let head = std::fs::read_to_string(r.join(".git/HEAD")).ok()?;
            let head = head.trim();
            Some(match head.strip_prefix("ref: refs/heads/") {
                Some(name) => name.to_owned(),
                None => head.chars().take(7).collect(), // HEAD suelto: hash corto
            })
        });
    }

    pub fn ui(&mut self, ui: &mut Ui, root: Option<&Path>) {
        let now = ui.input(|i| i.time);
        self.refresh_branch(now, root);

        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        ui.painter()
            .hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, LINE));

        let font = FontId::proportional(11.0);
        let cy = rect.center().y + 0.5;
        let mut x = rect.left() + 10.0;

        // Problemas: errores y avisos.
        let (errors, warnings) = self.problems;
        let group = Rect::from_min_size(pos2(x, cy - 9.0), vec2(70.0, 18.0));
        let response = ui.interact(group, ui.next_auto_id(), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(group, 4.0, overlay(15));
        }
        error_icon(
            ui,
            pos2(x + 12.0, cy),
            if errors > 0 { DANGER } else { MUTED },
        );
        ui.painter().text(
            pos2(x + 21.0, cy),
            Align2::LEFT_CENTER,
            errors,
            font.clone(),
            MUTED,
        );
        warning_icon(
            ui,
            pos2(x + 44.0, cy),
            if warnings > 0 { ACCENT } else { MUTED },
        );
        ui.painter().text(
            pos2(x + 53.0, cy),
            Align2::LEFT_CENTER,
            warnings,
            font.clone(),
            MUTED,
        );
        x = group.right() + 6.0;

        // Rama de git.
        if let Some(branch) = &self.branch {
            let label =
                ui.painter()
                    .layout_no_wrap(branch.clone(), FontId::proportional(12.0), MUTED);
            let chip = Rect::from_min_size(pos2(x, cy - 9.0), vec2(label.size().x + 30.0, 18.0));
            let response = ui.interact(chip, ui.next_auto_id(), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(chip, 4.0, overlay(26));
            }
            branch_icon(ui, pos2(chip.left() + 12.0, cy), ACCENT);
            ui.painter().galley(
                pos2(chip.left() + 24.0, cy - label.size().y / 2.0),
                label,
                if response.hovered() { TEXT } else { MUTED },
            );
        }

        // Campana de avisos.
        let bell = Rect::from_center_size(pos2(rect.right() - 20.0, cy), vec2(22.0, 22.0));
        let response = ui.interact(bell, ui.next_auto_id(), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(bell, 4.0, overlay(15));
        }
        bell_icon(
            ui,
            bell.center(),
            if response.hovered() { ACCENT } else { MUTED },
        );
        if self.notices > 0 {
            ui.painter()
                .circle_filled(bell.right_top() + vec2(-5.0, 6.0), 3.0, ACCENT);
        }
    }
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

fn branch_icon(ui: &Ui, c: Pos2, color: egui::Color32) {
    let p = ui.painter();
    let top = c + vec2(-2.5, -4.5);
    let bottom = c + vec2(-2.5, 4.5);
    let side = c + vec2(3.0, -1.5);
    p.circle_stroke(top, 1.8, stroke(color));
    p.circle_stroke(bottom, 1.8, stroke(color));
    p.circle_stroke(side, 1.8, stroke(color));
    p.line_segment(
        [top + vec2(0.0, 1.8), bottom - vec2(0.0, 1.8)],
        stroke(color),
    );
    p.line_segment(
        [side + vec2(0.0, 1.8), pos2(top.x, c.y + 1.0)],
        stroke(color),
    );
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
