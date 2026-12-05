//! Sección Roadmap: las fases con su avance (la actual abierta) y cada ítem con su estado.

use std::path::PathBuf;

use eframe::egui::{Sense, Ui, pos2, vec2};

use super::parts::{
    self, Chip, ROW, chip, chip_width, dashed_button, elided, icon, icon_button, label, note,
    paint_icon, pill,
};
use super::{Dialog, TuttiView, file_icon};
use crate::functions::tutti::ask;
use crate::functions::tutti::roadmap::{self, Item, Status};
use crate::i18n::t;
use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, OK, TEXT, WARNING, overlay};

fn status_tip(it: &Item) -> String {
    match it.status {
        Status::Done => "Hecho".to_owned(),
        Status::Active => format!("En marcha: {}/{} tareas", it.done, it.total),
        Status::Pending => "Sin spec todavía".to_owned(),
        Status::Unknown => "Sin casilla ni spec: el agente lo verifica en el código".to_owned(),
    }
}

impl TuttiView {
    pub(super) fn create_roadmap(&mut self, opened: &mut Option<PathBuf>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        match roadmap::create(&project) {
            Ok(file) => *opened = Some(file),
            Err(e) => self.error(e),
        }
        self.refresh();
    }

    pub(super) fn roadmap_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        let Some(map) = self.roadmap.take() else {
            return;
        };
        if !map.exists {
            note(
                ui,
                "El plan por fases, cada una con sus specs. Tutti lee .tutti/roadmap.md o, si no, el ROADMAP.md de la raíz.",
                MUTED.get(),
            );
            let create = dashed_button(ui, "Crear con plantilla", true, true, "");
            let (can, tip) = (self.can_ask(), self.ask_tip(t("rm.draftTip")));
            let draft = dashed_button(ui, t("rm.draft"), false, can, tip);
            let rel = map.rel.clone();
            self.roadmap = Some(map);
            if create {
                self.create_roadmap(opened);
            }
            if draft && let Some(project) = self.project.clone() {
                // La plantilla primero: el agente la rellena.
                match roadmap::create(&project) {
                    Ok(_) => self.send(ask::draft_roadmap(&project, &rel)),
                    Err(e) => self.error(e),
                }
                self.refresh();
            }
            return;
        }

        // El archivo y «¿Dónde nos quedamos?».
        // El botón conserva su tamaño; el nombre del archivo se recorta en lo que quede.
        let text = t("rm.resume");
        let (can, tip) = (self.can_ask(), self.ask_tip(t("rm.resumeTip")));
        let mut resume = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let button = chip_width(ui, text, true);
            let width = (ui.available_width() - button - 4.0).max(40.0);
            let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, 4.0, ACCENT_BG.get());
            }
            let cy = rect.center().y;
            let name = map.rel.rsplit('/').next().unwrap_or(&map.rel);
            file_icon(ui, name, false, false, pos2(rect.left() + 15.0, cy));
            let g = elided(ui, &map.rel, 12.0, TEXT.get(), rect.width() - 30.0);
            label(ui, rect.left() + 28.0, cy, g, false);
            if response.on_hover_text(&map.rel).clicked() {
                *opened = Some(map.file.clone());
            }
            resume = chip(ui, text, Some(icon!("route")), Chip::Accent, can, tip);
        });
        if resume && let Some(project) = self.project.clone() {
            self.send(ask::resume(&project, &map));
        }
        if map.phases.is_empty() {
            note(ui, "No tiene fases: cada «## …» es una fase", MUTED.get());
        } else if map.current.is_none() {
            note(ui, "Todas las fases están hechas", OK.get());
        }

        for (pi, phase) in map.phases.iter().enumerate() {
            let (done, total) = phase.progress();
            let finished = total > 0 && done == total;
            let current = map.current == Some(pi);
            let open = current != self.toggled.contains(&pi);
            let height = if total > 0 { 32.0 } else { 24.0 };
            let (rect, response, _) = parts::row(ui, height);
            let cy = rect.top() + 12.0;
            chevron(
                ui.painter(),
                pos2(rect.left() + 18.0, cy),
                open,
                MUTED.get(),
            );
            let mut right = rect.right() - 6.0;
            if total > 0 {
                let (fg, bg) = if finished {
                    (ACCENT.get(), ACCENT.get().gamma_multiply(0.2))
                } else {
                    (MUTED.get(), overlay(18))
                };
                right = pill(ui, right, cy, &format!("{done}/{total}"), fg, bg) - 4.0;
            }
            let color = if finished && !current {
                MUTED.get()
            } else {
                TEXT.get()
            };
            let x = rect.left() + 28.0;
            let g = elided(ui, &phase.title, 12.0, color, right - x);
            label(ui, x, cy, g, current);
            if total > 0 {
                let track = eframe::egui::Rect::from_min_max(
                    pos2(x, rect.bottom() - 8.0),
                    pos2(rect.right() - 6.0, rect.bottom() - 5.0),
                );
                ui.painter().rect_filled(track, 2.0, overlay(20));
                let mut bar = track;
                bar.set_width(track.width() * done as f32 / total as f32);
                if done > 0 {
                    ui.painter().rect_filled(
                        bar,
                        2.0,
                        if finished { OK.get() } else { ACCENT.get() },
                    );
                }
            }
            if response.clicked() && !self.toggled.remove(&pi) {
                self.toggled.insert(pi);
            }
            if !open {
                continue;
            }
            for (ii, it) in phase.items.iter().enumerate() {
                self.roadmap_item(ui, &map, it, (pi, ii), opened);
            }
        }
        self.roadmap = Some(map);
    }

    fn roadmap_item(
        &mut self,
        ui: &mut Ui,
        map: &roadmap::Roadmap,
        it: &Item,
        at: (usize, usize),
        opened: &mut Option<PathBuf>,
    ) {
        let next = map.next == Some(at);
        let (rect, response, hovered) = parts::row(ui, ROW);
        if next && !hovered {
            ui.painter()
                .rect_filled(rect, 4.0, ACCENT_BG.get().gamma_multiply(0.6));
        }
        let cy = rect.center().y;
        let (source, color) = match it.status {
            Status::Done => (icon!("check_circle"), OK.get()),
            Status::Active => (icon!("timelapse"), ACCENT.get()),
            Status::Pending => (icon!("radio_unchecked"), MUTED.get()),
            Status::Unknown => (icon!("help"), WARNING.get()),
        };
        paint_icon(ui, source, pos2(rect.left() + 36.0, cy), 13.0, color);
        let mut right = rect.right() - 6.0;
        // Los botones de la fila solo se ven con el ratón encima.
        if it.status == Status::Active && it.change.is_some() {
            if hovered
                && icon_button(
                    ui,
                    pos2(right - 10.0, cy),
                    ("rm-apply", it.line),
                    icon!("play"),
                    self.ask_tip(t("sp.apply")),
                    self.can_ask(),
                )
                .clicked()
                && let (Some(project), Some(change)) = (self.project.clone(), &it.change)
            {
                self.send(ask::apply(&project, change));
            }
            right -= 22.0;
        }
        if it.dir.is_none() && it.status != Status::Done {
            if hovered
                && icon_button(
                    ui,
                    pos2(right - 10.0, cy),
                    ("rm-spec", it.line),
                    icon!("note_add"),
                    "Crear la spec de este ítem",
                    true,
                )
                .clicked()
            {
                let text = match &it.change {
                    Some(change) if *change != it.text => format!("{change} — {}", it.text),
                    Some(change) => change.clone(),
                    None => it.text.clone(),
                };
                self.dialog = Some(Dialog::spec(text));
            }
            right -= 22.0;
        }
        if it.status == Status::Active && it.total > 0 {
            let text = format!("{}/{}", it.done, it.total);
            right = pill(ui, right, cy, &text, MUTED.get(), overlay(18)) - 4.0;
        }
        if next {
            right = pill(
                ui,
                right,
                cy,
                "siguiente",
                ACCENT.get(),
                ACCENT.get().gamma_multiply(0.2),
            ) - 4.0;
        }
        let text = match &it.change {
            Some(change) if *change != it.text => format!("{change} — {}", it.text),
            _ => it.text.clone(),
        };
        let done = it.status == Status::Done;
        let x = rect.left() + 47.0;
        let g = elided(
            ui,
            &text,
            12.0,
            if done { MUTED.get() } else { TEXT.get() },
            right - x,
        );
        let width = label(ui, x, cy, g, false);
        if done {
            ui.painter().hline(x..=x + width, cy, (1.0, overlay(75)));
        }
        let tip = match &it.change {
            Some(change) => format!("{} · {change}", status_tip(it)),
            None => status_tip(it),
        };
        if response.on_hover_text(tip).clicked() {
            *opened = Some(match &it.dir {
                // En marcha, sus tareas; si no, el primero de sus archivos que exista.
                Some(dir) => {
                    let first = if it.status == Status::Active && it.total > 0 {
                        "tasks.md"
                    } else {
                        "proposal.md"
                    };
                    [first, "requirements.md", "tasks.md", "design.md"]
                        .iter()
                        .map(|f| dir.join(f))
                        .find(|f| f.is_file())
                        .unwrap_or_else(|| map.file.clone())
                }
                None => map.file.clone(),
            });
        }
    }
}
