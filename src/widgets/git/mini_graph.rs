//! El grafo compacto del apartado «Git»: los commits de todas las ramas en una lista estrecha.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontId, Galley, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, Ui,
    epaint::CubicBezierShape,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use super::graph::color;
use crate::functions::git::ago;
use crate::functions::git::history::{self, Commit, Row};
use crate::i18n::{t, tv};
use crate::ui::theme::{ACCENT, BG, MUTED, PANEL, TEXT, overlay};

const HEIGHT: f32 = 40.0;
/// Ancho de cada carril.
const STEP: f32 = 13.0;
/// Carriles que se dibujan como mucho: más no caben junto al texto.
const LANES: usize = 5;

#[derive(Default)]
pub struct MiniGraph {
    commits: Vec<Commit>,
    rows: Vec<Row>,
    lanes: usize,
    /// Generación de git con la que se leyó.
    generation: Option<u64>,
}

impl MiniGraph {
    /// Devuelve `true` si se pulsó un commit.
    pub fn show(&mut self, ui: &mut Ui, top: &std::path::Path, generation: u64) -> bool {
        if self.generation != Some(generation) {
            self.generation = Some(generation);
            self.commits = history::log(top);
            (self.rows, self.lanes) = history::layout(&self.commits);
        }
        if self.commits.is_empty() {
            ui.label(
                egui::RichText::new(t("gg.noCommits"))
                    .size(11.0)
                    .color(MUTED.get()),
            );
            return false;
        }
        let graph = self.lanes.min(LANES) as f32 * STEP;
        let mut clicked = false;
        // La lista va en su propia tarjeta, para separarla de los cambios de arriba.
        let card = ui.available_rect_before_wrap();
        ui.painter().rect_filled(card, 14.0, overlay(7));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(5.0)));
        inner.set_clip_rect(card.shrink(2.0).intersect(ui.clip_rect()));
        inner.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("git-mini-graph")
            .auto_shrink([false, false])
            .show_rows(&mut inner, HEIGHT, self.commits.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let commit = &self.commits[i];
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
                    if response.hovered() {
                        ui.painter()
                            .rect_filled(rect.shrink2(vec2(0.0, 1.0)), 10.0, overlay(14));
                    }
                    rails(ui, rect, &self.rows[i], commit);
                    clicked |= row(ui, rect, graph, commit, response);
                }
            });
        ui.allocate_rect(card, Sense::hover());
        clicked
    }
}

/// El texto del commit en dos líneas: el asunto y, debajo, quién y cuándo, con la rama actual.
fn row(ui: &Ui, rect: Rect, graph: f32, commit: &Commit, response: egui::Response) -> bool {
    let x = rect.left() + graph + 8.0;
    let (top, bottom) = (rect.center().y - 8.0, rect.center().y + 8.0);
    let mut right = rect.right() - 8.0;
    let subject = elided(ui, &commit.subject, 12.0, TEXT.get(), right - x);
    ui.painter()
        .galley(pos2(x, top - subject.size().y / 2.0), subject, TEXT.get());

    // La rama en la que se está, en una píldora al final de la segunda línea.
    if let Some(branch) = commit.refs.iter().find_map(|r| r.strip_prefix("HEAD -> ")) {
        let name = elided(ui, branch, 10.0, BG.get(), (right - x) * 0.5);
        let pill = Rect::from_min_max(
            pos2(right - name.size().x - 12.0, bottom - 7.5),
            pos2(right, bottom + 7.5),
        );
        ui.painter().rect_filled(pill, 7.5, ACCENT.get());
        ui.painter()
            .galley(pill.center() - name.size() / 2.0, name, BG.get());
        right = pill.left() - 6.0;
    }
    let when = ago(commit.time);
    let detail = format!("{} · {when}", commit.author);
    let detail = elided(ui, &detail, 10.5, MUTED.get(), right - x);
    ui.painter()
        .galley(pos2(x, bottom - detail.size().y / 2.0), detail, MUTED.get());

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
    let x = |lane: usize| rect.left() + lane as f32 * STEP + STEP / 2.0 + 2.0;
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
