//! El grafo compacto del apartado «Git»: los commits de todas las ramas en una lista estrecha.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontId, Galley, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, Ui,
    epaint::CubicBezierShape,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use super::graph::{badges, chip, color, uncommitted_dot, uncommitted_thread};
use crate::functions::git::ago;
use crate::functions::git::history::{self, Commit, Row};
use crate::i18n::{t, tv};
use crate::ui::theme::{ACCENT, MUTED, PANEL, TEXT, overlay};

const HEIGHT: f32 = 40.0;
/// Ancho de cada carril.
const STEP: f32 = 13.0;
/// Carriles que se dibujan como mucho: más no caben junto al texto.
const LANES: usize = 5;

#[derive(Default)]
pub struct MiniGraph {
    log: history::Log,
}

impl MiniGraph {
    /// `changes` son los archivos sin commit. Devuelve `true` si se pulsó una fila.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        top: &std::path::Path,
        generation: u64,
        changes: usize,
    ) -> bool {
        let ctx = ui.ctx().clone();
        self.log
            .refresh(top, generation, move || ctx.request_repaint());
        if self.log.commits.is_empty() {
            ui.label(
                egui::RichText::new(t("gg.noCommits"))
                    .size(11.0)
                    .color(MUTED.get()),
            );
            return false;
        }
        let graph = self.log.lanes.min(LANES) as f32 * STEP;
        let mut clicked = false;
        // La lista va en su propia tarjeta, para separarla de los cambios de arriba.
        let card = ui.available_rect_before_wrap();
        ui.painter().rect_filled(card, 14.0, overlay(7));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(5.0)));
        inner.set_clip_rect(card.shrink(2.0).intersect(ui.clip_rect()));
        inner.spacing_mut().item_spacing.y = 0.0;
        let head = self.log.commits.iter().position(Commit::is_head);
        // Con cambios sin commit se añade una fila arriba.
        let extra = usize::from(changes > 0 && head.is_some());
        let total = self.log.commits.len() + extra;
        ScrollArea::vertical()
            .id_salt("git-mini-graph")
            .auto_shrink([false, false])
            .show_rows(&mut inner, HEIGHT, total, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
                    if response.hovered() {
                        ui.painter()
                            .rect_filled(rect.shrink2(vec2(0.0, 1.0)), 10.0, overlay(14));
                    }
                    if i < extra {
                        let lane = head.map_or(0, |h| self.log.rows[h].lane);
                        let c = pos2(lane_x(rect, lane), rect.center().y);
                        uncommitted_dot(ui, c, (head == Some(0)).then_some(rect.bottom()));
                        let text = tv("gg.uncommitted", &[("n", &changes.to_string())]);
                        let x = rect.left() + graph + 8.0;
                        let text = elided(ui, &text, 12.0, TEXT.get(), rect.right() - 8.0 - x);
                        ui.painter().galley(
                            pos2(x, rect.center().y - text.size().y / 2.0),
                            text,
                            TEXT.get(),
                        );
                        clicked |= response.clicked();
                        continue;
                    }
                    let at = i - extra;
                    let commit = &self.log.commits[at];
                    let lane = &self.log.rows[at];
                    rails(ui, rect, lane, commit);
                    if extra == 1 && at == 0 && head == Some(0) {
                        let x = lane_x(rect, lane.lane);
                        uncommitted_thread(ui, x, rect.top(), rect.center().y - 7.5);
                    }
                    clicked |= row(ui, rect, graph, commit, lane_color(lane.color), response);
                }
            });
        ui.allocate_rect(card, Sense::hover());
        clicked
    }
}

/// El texto del commit en dos líneas: el asunto y, debajo, sus ramas y tags, quién y cuándo.
fn row(
    ui: &Ui,
    rect: Rect,
    graph: f32,
    commit: &Commit,
    lane: Color32,
    response: egui::Response,
) -> bool {
    let x = rect.left() + graph + 8.0;
    let (top, bottom) = (rect.center().y - 8.0, rect.center().y + 9.0);
    let right = rect.right() - 8.0;
    let subject = elided(ui, &commit.subject, 12.0, TEXT.get(), right - x);
    ui.painter()
        .galley(pos2(x, top - subject.size().y / 2.0), subject, TEXT.get());

    let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(right, rect.bottom()));
    let painter = ui.painter_at(clip.intersect(ui.clip_rect()));
    let mut next = x;
    for badge in badges(&commit.refs) {
        next = chip(&painter, pos2(next, bottom), &badge, lane).right() + 4.0;
    }
    let when = ago(commit.time);
    // Si las etiquetas llenan la línea, quién y cuándo quedan en la ayuda.
    if right - next > 30.0 {
        let detail = format!("{} · {when}", commit.author);
        let detail = elided(ui, &detail, 10.5, MUTED.get(), right - next);
        ui.painter().galley(
            pos2(next, bottom - detail.size().y / 2.0),
            detail,
            MUTED.get(),
        );
    }

    let tip = tv(
        "gg.rowTip",
        &[
            ("hash", &commit.hash),
            ("author", &commit.author),
            ("date", &when),
        ],
    );
    response
        .on_hover_text(format!("{}\n{tip}", commit.subject))
        .clicked()
}

/// Una línea de texto, cortada con «…» al llegar a `width`.
fn elided(ui: &Ui, text: &str, size: f32, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), color);
    job.wrap = TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

fn lane_x(rect: Rect, lane: usize) -> f32 {
    rect.left() + lane as f32 * STEP + STEP / 2.0 + 2.0
}

/// El color de un carril: el primero es el acento del tema.
fn lane_color(index: usize) -> Color32 {
    if index == 0 {
        ACCENT.get()
    } else {
        color(index)
    }
}

/// Los carriles de la fila, finos, y el punto del commit: hueco en una fusión y con halo en el que
/// se está.
fn rails(ui: &Ui, rect: Rect, row: &Row, commit: &Commit) {
    let p = ui.painter();
    let x = |lane: usize| lane_x(rect, lane);
    let (top, mid, bottom) = (rect.top(), rect.center().y, rect.bottom());
    let stroke = |c| Stroke::new(2.0, lane_color(c).gamma_multiply(0.55));
    let curve = |from: Pos2, to: Pos2, c: usize| {
        let half = (from.y + to.y) / 2.0;
        p.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(
            [from, pos2(from.x, half), pos2(to.x, half), to],
            false,
            Color32::TRANSPARENT,
            stroke(c),
        )));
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
    let fill = lane_color(row.color);
    if commit.is_head() {
        p.circle_filled(center, 7.5, fill.gamma_multiply(0.3));
    }
    if commit.parents.len() > 1 {
        p.circle(center, 3.0, PANEL.get(), Stroke::new(1.6, fill));
    } else {
        p.circle_filled(center, 4.0, fill);
    }
}
