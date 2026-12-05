//! El grafo de dependencias entre roles. Al pulsar uno se resaltan sus conexiones.

use std::path::Path;

use eframe::egui::{
    self, Align2, FontId, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

use crate::functions::orchestra::plan;
use crate::functions::orchestra::role_graph::{self, Layout, Node};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::theme::{ACCENT, ACCENT_BG, LINE, MUTED, OK, SURFACE, TEXT, WARNING};

const NODE: egui::Vec2 = egui::Vec2::new(168.0, 58.0);
const GAP: egui::Vec2 = egui::Vec2::new(36.0, 56.0);
const PAD: f32 = 24.0;

pub struct Graph {
    layout: Layout,
    selected: Option<String>,
}

pub enum Outcome {
    Open,
    Closed,
    /// Editar ese rol.
    Edit(String),
}

impl Graph {
    pub fn new(project: &Path) -> Self {
        Self {
            layout: role_graph::layout(&plan::roles(project)),
            selected: None,
        }
    }

    fn rect(origin: Pos2, node: &Node) -> Rect {
        let step = NODE + GAP;
        let at = vec2(node.slot * step.x, node.level as f32 * step.y);
        Rect::from_min_size(origin + vec2(PAD, PAD) + at, NODE)
    }

    fn draw(&mut self, ui: &mut Ui) {
        let columns = self.layout.columns as f32;
        let rows = self.layout.rows as f32;
        let size = vec2(
            PAD * 2.0 + columns * NODE.x + (columns - 1.0) * GAP.x,
            PAD * 2.0 + rows * NODE.y + (rows - 1.0) * GAP.y,
        );
        let (area, background) = ui.allocate_exact_size(size, Sense::click());
        if background.clicked() {
            self.selected = None;
        }
        let nodes = &self.layout.nodes;
        let focus = self.selected.clone();
        let painter = ui.painter();
        // Las flechas van debajo de las cajas.
        for to in nodes {
            for dep in &to.deps {
                let Some(from) = nodes.iter().find(|n| &n.id == dep) else {
                    continue;
                };
                let (a, b) = (Self::rect(area.min, from), Self::rect(area.min, to));
                let (color, width) = match &focus {
                    None => (LINE.get(), 1.5),
                    Some(id) if id == &to.id => (ACCENT.get(), 2.2),
                    Some(id) if id == &from.id => (OK.get(), 2.2),
                    Some(_) => (LINE.get().gamma_multiply(0.25), 1.0),
                };
                let stroke = Stroke::new(width, color);
                // Baja, recorre un pasillo encima del destino y entra por arriba.
                let lane = b.top() - GAP.y / 3.0;
                let points = vec![
                    a.center_bottom(),
                    pos2(a.center().x, lane),
                    pos2(b.center().x, lane),
                    b.center_top(),
                ];
                painter.add(egui::Shape::line(points, stroke));
                let tip = b.center_top();
                for side in [-4.0, 4.0] {
                    painter.line_segment([tip + vec2(side, -6.0), tip], stroke);
                }
            }
        }
        for node in nodes {
            let rect = Self::rect(area.min, node);
            let linked = focus.as_ref().is_none_or(|id| {
                id == &node.id
                    || node.deps.contains(id)
                    || nodes
                        .iter()
                        .any(|n| &n.id == id && n.deps.contains(&node.id))
            });
            let fade = if linked { 1.0 } else { 0.35 };
            let border = if node.missing {
                WARNING.get()
            } else if focus.as_ref() == Some(&node.id) {
                TEXT.get()
            } else if node.deps.is_empty() || node.deps.len() > 1 {
                ACCENT.get()
            } else {
                LINE.get()
            };
            let fill = if node.deps.len() > 1 {
                ACCENT_BG.get()
            } else {
                SURFACE.get()
            };
            let painter = ui.painter();
            painter.rect(
                rect,
                10.0,
                fill,
                Stroke::new(1.0, border.gamma_multiply(fade)),
                StrokeKind::Inside,
            );
            let clipped = painter.with_clip_rect(rect.shrink(4.0).intersect(painter.clip_rect()));
            let detail = if node.missing {
                t("rg.missing").to_owned()
            } else if node.deps.is_empty() {
                node.agent.clone()
            } else {
                let needs = tv("rg.needs", &[("n", &node.deps.len().to_string())]);
                format!("{} {needs}", node.agent).trim().to_owned()
            };
            clipped.text(
                rect.center() - vec2(0.0, 9.0),
                Align2::CENTER_CENTER,
                &node.title,
                FontId::proportional(13.0),
                TEXT.get().gamma_multiply(fade),
            );
            clipped.text(
                rect.center() + vec2(0.0, 12.0),
                Align2::CENTER_CENTER,
                detail,
                FontId::proportional(10.0),
                MUTED.get().gamma_multiply(fade),
            );
            let id = ui.scope_id().with(("role-node", &node.id));
            if ui.interact(rect, id, Sense::click()).clicked() {
                self.selected = Some(node.id.clone());
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let screen = ctx.content_rect();
        let width = (screen.width() - 80.0).min(860.0);
        let height = (screen.height() * 0.55).max(200.0);
        let mut outcome = Outcome::Open;
        let closed = dialog::show(ctx, "role-graph", width, Some(t("rg.title")), |ui| {
            dialog::text(ui, t("rg.subtitle"));
            if self.layout.nodes.is_empty() {
                dialog::text(ui, t("rg.empty"));
                return;
            }
            ScrollArea::both()
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| self.draw(ui));
            if self.layout.cycles {
                let text = RichText::new(t("rg.cycle")).size(11.0);
                ui.label(text.color(WARNING.get()));
            }
            // Solo se edita un rol que exista.
            let real = self
                .selected
                .as_ref()
                .filter(|id| self.layout.nodes.iter().any(|n| &&n.id == id && !n.missing));
            dialog::actions(ui, |ui| {
                let label = t("fs.editRole");
                if dialog::button(ui, label, Kind::Primary, real.is_some()).clicked()
                    && let Some(id) = real
                {
                    outcome = Outcome::Edit(id.clone());
                }
            });
        });
        match outcome {
            Outcome::Open if closed => Outcome::Closed,
            other => other,
        }
    }
}
