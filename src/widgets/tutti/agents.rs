//! Sección «Instrucciones para agentes»: el AGENTS.md con su bloque y lo que reciben los agentes.

use std::path::PathBuf;

use eframe::egui::{self, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::parts::{Chip, chip, elided, icon, label, note, pill};
use super::{Dialog, TuttiView};
use crate::functions::tutti::agents_md::{self, Source};
use crate::functions::tutti::ask;
use crate::i18n::t;
use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, DANGER, LINE, MUTED, TEXT, overlay};

/// A partir de aquí se avisa: cada agente lo lee entero al empezar.
const BIG_TOKENS: usize = 3000;

impl TuttiView {
    pub(super) fn agents_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        let (Some(project), Some(pointer)) = (self.project.clone(), self.pointer.take()) else {
            return;
        };
        let ok = pointer.has_block && pointer.up_to_date;
        let status = if !pointer.exists {
            "AGENTS.md no existe: crea uno que apunte a .tutti"
        } else if !pointer.has_block {
            "AGENTS.md no apunta a .tutti"
        } else if !pointer.up_to_date {
            "El bloque de AGENTS.md está desactualizado"
        } else {
            "AGENTS.md apunta a .tutti"
        };
        note(
            ui,
            "El archivo AGENTS.md: lo primero que leen los agentes de tu proyecto. Aquí apunta a .tutti para que sepan dónde está el resto.",
            MUTED.get(),
        );
        if pointer.exists {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                let link = egui::Label::new(
                    RichText::new("Abrir AGENTS.md")
                        .size(11.0)
                        .color(MUTED.get())
                        .underline(),
                )
                .sense(Sense::click());
                if ui.add(link).clicked() {
                    *opened = Some(pointer.file.clone());
                }
            });
        }
        ui.add_space(4.0);
        note(ui, status, if ok { ACCENT.get() } else { TEXT.get() });
        ui.add_space(4.0);

        let (mut write, mut remove, mut create) = (false, false, false);
        let (mut fill, mut generate) = (false, false);
        let can = self.can_ask();
        let fill_tip = self.ask_tip(t("tutti.agentsFillTip"));
        let generate_tip = self.ask_tip(t("ctx.generateTip"));
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if !pointer.exists {
                create = chip(ui, "Crear AGENTS.md", None, Chip::Accent, true, "");
            }
            if pointer.exists && !pointer.own_content {
                fill = chip(ui, t("tutti.agentsFill"), None, Chip::Accent, can, fill_tip);
            }
            if pointer.exists && !ok {
                let text = if pointer.has_block {
                    "Actualizar"
                } else {
                    "Añadir el bloque"
                };
                write = chip(ui, text, None, Chip::Accent, true, "");
            }
            if pointer.has_block {
                remove = chip(ui, "Quitar el bloque", None, Chip::Plain, true, "");
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            generate = chip(
                ui,
                t("ctx.generate"),
                Some(icon!("auto_awesome")),
                Chip::Accent,
                can,
                generate_tip,
            );
        });
        ui.add_space(6.0);
        self.received(ui, opened);
        self.pointer = Some(pointer);

        if fill {
            self.send(ask::fill_agents_md(&project, &self.data));
        }
        if generate {
            if ask::context_written(&project) {
                self.dialog = Some(Dialog::ReplaceContext);
            } else {
                self.generate_context();
            }
        }
        let result = if write || create {
            agents_md::write(&project).map(Some)
        } else if remove {
            agents_md::remove(&project).map(|()| None)
        } else {
            return;
        };
        match result {
            Ok(file) => {
                if create {
                    *opened = file;
                }
            }
            Err(e) => self.error(e),
        }
        self.changed = true;
        self.refresh();
    }

    pub(super) fn generate_context(&mut self) {
        let Some(project) = self.project.clone() else {
            return;
        };
        match ask::context(&project) {
            Ok(prompt) => self.send(prompt),
            Err(e) => self.error(e),
        }
    }

    /// «Lo que reciben los agentes»: el total de tokens y, desplegado, de qué archivos.
    fn received(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        let total: usize = self.sources.iter().map(Source::tokens).sum();
        let card = egui::Frame::NONE
            .outer_margin(egui::Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                let cy = rect.center().y;
                let color = if response.hovered() { TEXT.get() } else { MUTED.get() };
                chevron(
                    ui.painter(),
                    pos2(rect.left() + 12.0, cy),
                    self.show_sources,
                    color,
                );
                let tokens = ui.painter().layout_no_wrap(
                    format!("~{total} tokens"),
                    egui::FontId::proportional(11.0),
                    if total > BIG_TOKENS { DANGER.get() } else { ACCENT.get() },
                );
                let right = rect.right() - 8.0 - tokens.size().x;
                label(ui, right, cy, tokens, false);
                let x = rect.left() + 22.0;
                let g = elided(ui, "Lo que reciben los agentes", 11.0, color, right - x - 6.0);
                label(ui, x, cy, g, false);
                if response.clicked() {
                    self.show_sources = !self.show_sources;
                }
                if !self.show_sources {
                    return;
                }
                ui.painter()
                    .hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, LINE.get()));
                if self.sources.is_empty() {
                    note(ui, "Todavía no hay nada que entregar.", MUTED.get());
                }
                for source in &self.sources {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4.0, overlay(12));
                    }
                    let cy = rect.center().y;
                    let tokens = ui.painter().layout_no_wrap(
                        format!("~{} tokens", source.tokens()),
                        egui::FontId::proportional(11.0),
                        MUTED.get(),
                    );
                    let mut right = rect.right() - 8.0 - tokens.size().x;
                    label(ui, right, cy, tokens, false);
                    right -= 6.0;
                    if let Some((mode, full)) = source.mode {
                        let text = if full {
                            mode.label().to_owned()
                        } else {
                            format!("{} · solo listado", mode.label())
                        };
                        right = pill(ui, right, cy, &text, MUTED.get(), overlay(18)) - 6.0;
                    }
                    let x = rect.left() + 10.0;
                    let g = elided(ui, &source.name, 11.0, TEXT.get(), right - x);
                    label(ui, x, cy, g, false);
                    if response
                        .on_hover_text(source.file.display().to_string())
                        .clicked()
                    {
                        *opened = Some(source.file.clone());
                    }
                }
                if total > BIG_TOKENS {
                    note(
                        ui,
                        "Es largo: cada agente lo lee entero al empezar y gasta tokens. Conviene acortarlo.",
                        DANGER.get(),
                    );
                }
            })
            .response
            .rect;
        ui.painter().rect_stroke(
            card.shrink2(vec2(8.0, 0.0)),
            6.0,
            Stroke::new(1.0, LINE.get()),
            StrokeKind::Inside,
        );
    }
}
