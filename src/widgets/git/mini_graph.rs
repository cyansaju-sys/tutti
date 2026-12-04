//! El grafo compacto del apartado «Git»: los commits de todas las ramas en una lista estrecha.

use eframe::egui::{self, Align2, FontId, Rect, ScrollArea, Sense, Ui, pos2, vec2};

use super::graph::{STEP, lines};
use crate::functions::git::ago;
use crate::functions::git::history::{self, Commit, Row};
use crate::i18n::{t, tv};
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT};

const HEIGHT: f32 = 22.0;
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
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("git-mini-graph")
            .auto_shrink([false, false])
            .show_rows(ui, HEIGHT, self.commits.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let commit = &self.commits[i];
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4.0, ACCENT_BG.get());
                    }
                    lines(ui, rect, &self.rows[i], commit);
                    let mut right = rect.right() - 4.0;
                    // La rama en la que se está, en una píldora al final.
                    if let Some(branch) =
                        commit.refs.iter().find_map(|r| r.strip_prefix("HEAD -> "))
                    {
                        let g = ui.painter().layout_no_wrap(
                            branch.to_owned(),
                            FontId::proportional(10.0),
                            ACCENT.get(),
                        );
                        let pill = Rect::from_min_max(
                            pos2(right - g.size().x - 10.0, rect.center().y - 8.0),
                            pos2(right, rect.center().y + 8.0),
                        );
                        ui.painter()
                            .rect_filled(pill, 8.0, ACCENT.get().gamma_multiply(0.2));
                        ui.painter()
                            .galley(pill.center() - g.size() / 2.0, g, ACCENT.get());
                        right = pill.left() - 4.0;
                    }
                    let x = rect.left() + graph + 4.0;
                    let clip =
                        Rect::from_min_max(pos2(x, rect.top()), pos2(right.max(x), rect.bottom()));
                    let painter = ui.painter_at(clip);
                    let subject = painter.text(
                        pos2(x, rect.center().y),
                        Align2::LEFT_CENTER,
                        &commit.subject,
                        FontId::proportional(12.0),
                        TEXT.get(),
                    );
                    painter.text(
                        pos2(subject.right() + 8.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &commit.author,
                        FontId::proportional(10.5),
                        MUTED.get(),
                    );
                    let tip = tv(
                        "gg.rowTip",
                        &[
                            ("hash", &commit.hash),
                            ("author", &commit.author),
                            ("date", &ago(commit.time)),
                        ],
                    );
                    clicked |= response
                        .on_hover_text(format!("{}\n{tip}", commit.subject))
                        .clicked();
                }
            });
        clicked
    }
}
