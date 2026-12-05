//! Documentación, Specs, Hooks, Steering y Skills.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Key, Sense, Ui, pos2, vec2};

use super::choice::Choice;
use super::parts::{
    self, ROW, dashed_button, elided, icon, icon_button, label, note, paint_icon, pill, switch,
};
use super::{Creating, Dialog, TuttiView, file_icon};
use crate::functions::tutti::ask;
use crate::functions::tutti::forms::Form;
use crate::functions::tutti::hooks::{self, Hook};
use crate::functions::tutti::skills;
use crate::functions::tutti::{DOC_CATEGORIES, Entry, Section, category, create_doc};
use crate::i18n::t;
use crate::ui::glyphs::chevron;
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, MUTED, TEXT, WARNING, overlay};

/// Fila de un archivo o carpeta: icono y nombre desde `indent`.
fn entry_row(ui: &mut Ui, entry: &Entry, indent: f32) -> egui::Response {
    let (rect, response, _) = parts::row(ui, ROW);
    let cy = rect.center().y;
    file_icon(
        ui,
        &entry.name,
        entry.is_dir,
        false,
        pos2(rect.left() + indent + 7.0, cy),
    );
    let x = rect.left() + indent + 20.0;
    let g = elided(ui, &entry.name, 12.0, TEXT.get(), rect.right() - 6.0 - x);
    label(ui, x, cy, g, false);
    response.on_hover_text(entry.path.display().to_string())
}

/// Fila que despliega su contenido: flecha, nombre y un contador.
fn group_row(
    ui: &mut Ui,
    name: &str,
    open: bool,
    count: Option<(String, bool)>,
) -> (egui::Rect, egui::Response, bool) {
    let (rect, response, hovered) = parts::row(ui, ROW);
    let cy = rect.center().y;
    chevron(
        ui.painter(),
        pos2(rect.left() + 18.0, cy),
        open,
        MUTED.get(),
    );
    let mut right = rect.right() - 6.0;
    if let Some((text, finished)) = count {
        let (fg, bg) = if finished {
            (ACCENT.get(), ACCENT.get().gamma_multiply(0.2))
        } else {
            (MUTED.get(), overlay(18))
        };
        // Deja sitio al botón que va a la derecha del todo en las specs.
        right = pill(ui, right - 22.0, cy, &text, fg, bg) - 4.0;
    }
    let x = rect.left() + 28.0;
    let g = elided(ui, name, 12.0, TEXT.get(), right - x);
    label(ui, x, cy, g, true);
    (rect, response, hovered)
}

/// Lo que se abre de una skill: su SKILL.md.
fn skill_file(dir: &Path) -> Option<PathBuf> {
    crate::functions::tutti::list(dir)
        .into_iter()
        .find(|(n, _, _)| n.eq_ignore_ascii_case("skill.md"))
        .map(|(_, path, _)| path)
}

impl TuttiView {
    fn flip(&mut self, key: String) {
        if !self.expanded.remove(&key) {
            self.expanded.insert(key);
        }
    }

    pub(super) fn docs_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        if self.creating.is_some() {
            self.create_doc_rows(ui, opened);
        }
        let docs = std::mem::take(&mut self.data.docs);
        for doc in &docs {
            if !doc.entry.is_dir {
                if entry_row(ui, &doc.entry, 16.0).clicked() {
                    *opened = Some(doc.entry.path.clone());
                }
                continue;
            }
            let key = format!("docs/{}", doc.entry.name);
            let open = self.expanded.contains(&key);
            let (rect, response, _) = parts::row(ui, ROW);
            let cy = rect.center().y;
            chevron(
                ui.painter(),
                pos2(rect.left() + 18.0, cy),
                open,
                MUTED.get(),
            );
            let count = doc.children.len().to_string();
            let right = pill(ui, rect.right() - 6.0, cy, &count, MUTED.get(), overlay(18)) - 4.0;
            let x = rect.left() + 28.0;
            let g = elided(ui, category(&doc.entry.name), 12.0, TEXT.get(), right - x);
            label(ui, x, cy, g, true);
            if response.clicked() {
                self.flip(key.clone());
            }
            if self.expanded.contains(&key) {
                for child in &doc.children {
                    if entry_row(ui, child, 36.0).clicked() && !child.is_dir {
                        *opened = Some(child.path.clone());
                    }
                }
            }
        }
        let overview = docs.iter().any(|d| d.entry.name == "overview.md");
        self.data.docs = docs;
        if self.creating.is_none() {
            ui.add_space(4.0);
            let (can, tip) = (self.can_ask(), self.ask_tip(t("tutti.overviewTip")));
            if !overview
                && dashed_button(ui, t("tutti.overviewAgent"), false, can, tip)
                && let Some(project) = self.project.clone()
            {
                match ask::overview(&project) {
                    Ok(prompt) => self.send(prompt),
                    Err(e) => self.error(e),
                }
                self.refresh();
            }
            if dashed_button(ui, t("tutti.docsTip"), true, true, "") {
                self.start_doc();
            }
        }
    }

    pub(super) fn start_doc(&mut self) {
        self.creating = Some(Creating {
            category: 1,
            name: String::new(),
            error: None,
        });
    }

    /// El campo del nombre del documento nuevo y las categorías para elegir dónde va.
    fn create_doc_rows(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        let (Some(project), Some(mut c)) = (self.project.clone(), self.creating.take()) else {
            return;
        };
        let response = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.add(
                    input::single(&mut c.name, t("tutti.nameFile"))
                        .id(ui.scope_id().with("tutti-create"))
                        .desired_width(f32::INFINITY),
                )
            })
            .inner;
        let chips = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for (i, id) in DOC_CATEGORIES.iter().enumerate() {
                        let on = c.category == i;
                        let color = if on { ACCENT.get() } else { MUTED.get() };
                        let g = ui.painter().layout_no_wrap(
                            category(id).to_owned(),
                            egui::FontId::proportional(10.0),
                            color,
                        );
                        let (rect, r) =
                            ui.allocate_exact_size(g.size() + vec2(16.0, 6.0), Sense::click());
                        let fill = if on { ACCENT_BG.get() } else { overlay(15) };
                        ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
                        ui.painter()
                            .galley(rect.center() - g.size() / 2.0, g, color);
                        if r.clicked() {
                            c.category = i;
                        }
                    }
                });
            })
            .response
            .rect;
        if let Some(error) = &c.error {
            note(ui, error, DANGER.get());
        }
        // Pulsar una categoría no cuenta como salir del campo.
        let on_chips = ui.rect_contains_pointer(chips)
            && ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if escape {
            return;
        }
        if on_chips || (!response.has_focus() && !response.lost_focus()) {
            response.request_focus();
            self.creating = Some(c);
            return;
        }
        if !response.lost_focus() {
            self.creating = Some(c);
            return;
        }
        let name = c.name.trim();
        if name.is_empty() {
            return;
        }
        match create_doc(&project, DOC_CATEGORIES[c.category], name) {
            Ok(file) => {
                self.expanded
                    .insert(format!("docs/{}", DOC_CATEGORIES[c.category]));
                *opened = Some(file);
                self.refresh();
            }
            Err(e) if enter => {
                c.error = Some(e);
                response.request_focus();
                self.creating = Some(c);
            }
            Err(e) => self.error(e),
        }
    }

    pub(super) fn specs_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        if self.data.specs.is_empty() {
            note(ui, t("sp.noSpecs"), MUTED.get());
        }
        let specs = std::mem::take(&mut self.data.specs);
        for spec in &specs {
            let key = format!("specs/{}", spec.name);
            let open = self.expanded.contains(&key);
            let count = (spec.total > 0).then(|| {
                (
                    format!("{}/{}", spec.done, spec.total),
                    spec.done == spec.total,
                )
            });
            let (rect, response, hovered) = group_row(ui, &spec.name, open, count);
            if hovered
                && icon_button(
                    ui,
                    pos2(rect.right() - 14.0, rect.center().y),
                    ("spec-apply", &spec.name),
                    icon!("play"),
                    self.ask_tip(t("sp.apply")),
                    self.can_ask(),
                )
                .clicked()
                && let Some(project) = self.project.clone()
            {
                self.send(ask::apply(&project, &spec.name));
            }
            let response = if spec.total > 0 {
                response.on_hover_text(format!("{}/{} tareas", spec.done, spec.total))
            } else {
                response
            };
            if response.clicked() {
                self.flip(key.clone());
            }
            if self.expanded.contains(&key) {
                for file in &spec.files {
                    if entry_row(ui, file, 36.0).clicked() {
                        *opened = Some(file.path.clone());
                    }
                }
            }
        }
        self.data.specs = specs;
    }

    pub(super) fn hooks_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        let hooks = std::mem::take(&mut self.data.hooks);
        let mut changed = false;
        for hook in &hooks {
            changed |= self.hook_row(ui, hook, opened);
        }
        let empty = hooks.is_empty();
        self.data.hooks = hooks;
        if changed {
            self.changed = true;
            self.refresh();
        }
        if empty && dashed_button(ui, t("tutti.add.hooks"), true, true, "") {
            self.choice = Some(Choice::default());
        }
    }

    /// Devuelve si cambió el archivo del hook.
    fn hook_row(&mut self, ui: &mut Ui, hook: &Hook, opened: &mut Option<PathBuf>) -> bool {
        let (rect, response, hovered) = parts::row(ui, 44.0);
        let cy = rect.center().y;
        let source = if hook.action == "agent" {
            icon!("robot")
        } else {
            icon!("terminal")
        };
        paint_icon(ui, source, pos2(rect.left() + 20.0, cy), 15.0, MUTED.get());
        let mut changed = false;
        let mut right = rect.right() - 6.0;
        if hook.error.is_none() {
            let on = hook.enabled && self.data.trusted;
            let id = ("hook-switch", &hook.file, hook.index);
            if switch(ui, pos2(right - 14.0, cy), id, on, t("tutti.hookToggle")) {
                if !self.data.trusted {
                    self.dialog = Some(Dialog::Trust);
                } else {
                    match hooks::set_enabled(&hook.file, hook.index, !hook.enabled) {
                        Ok(()) => changed = true,
                        Err(e) => self.error(e),
                    }
                }
            }
            right -= 32.0;
        }
        if hovered
            && icon_button(
                ui,
                pos2(right - 10.0, cy),
                ("hook-edit", &hook.file, hook.index),
                icon!("edit"),
                t("tutti.hookEdit"),
                true,
            )
            .clicked()
        {
            match Form::edit_hook(&hook.file, hook.index) {
                Some(form) => self.form = Some(form),
                None => self.error(t("hf.editFail").to_owned()),
            }
        }
        right -= 22.0;
        let x = rect.left() + 33.0;
        let top = rect.top() + 14.0;
        let badge = (!hook.trigger.is_empty()).then(|| {
            ui.painter()
                .layout_no_wrap(
                    hook.trigger.clone(),
                    egui::FontId::proportional(9.0),
                    MUTED.get(),
                )
                .size()
                .x
                + 12.0
        });
        let room = right - x - badge.map_or(0.0, |w| w + 6.0);
        let g = elided(ui, &hook.name, 12.0, TEXT.get(), room.max(30.0));
        let width = label(ui, x, top, g, false);
        let mut badge_rect = None;
        if let Some(w) = badge {
            let (fg, bg) = if hook.supported {
                (MUTED.get(), overlay(18))
            } else {
                (WARNING.get(), WARNING.get().gamma_multiply(0.15))
            };
            let end = (x + width + 6.0 + w).min(right);
            let start = pill(ui, end, top, &hook.trigger, fg, bg);
            badge_rect = Some(egui::Rect::from_min_max(
                pos2(start, top - 8.0),
                pos2(end, top + 8.0),
            ));
        }
        let (subtitle, color) = match &hook.error {
            Some(error) => (error.clone(), DANGER.get()),
            None if hook.matcher.is_empty() => (hook.action.clone(), MUTED.get()),
            None => (format!("{} · {}", hook.action, hook.matcher), MUTED.get()),
        };
        let g = elided(ui, &subtitle, 10.0, color, right - x);
        label(ui, x, rect.top() + 31.0, g, false);
        let tip = if !hook.supported
            && hook.error.is_none()
            && badge_rect.is_some_and(|r| ui.rect_contains_pointer(r))
        {
            t("tutti.hookNoRun").to_owned()
        } else if let Some(error) = &hook.error {
            error.clone()
        } else if !hook.description.is_empty() {
            hook.description.clone()
        } else {
            hook.file.display().to_string()
        };
        if response.on_hover_text(tip).clicked() {
            *opened = Some(hook.file.clone());
        }
        changed
    }

    pub(super) fn steering_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        for (entry, info) in &self.data.steering {
            let Some(info) = info else {
                if entry_row(ui, entry, 16.0).clicked() && !entry.is_dir {
                    *opened = Some(entry.path.clone());
                }
                continue;
            };
            let (rect, response, _) = parts::row(ui, ROW);
            let cy = rect.center().y;
            // Las guías llevan una brújula en lugar del icono de Markdown.
            paint_icon(
                ui,
                icon!("compass"),
                pos2(rect.left() + 23.0, cy),
                15.0,
                ACCENT.get(),
            );
            let badge = if info.global {
                format!("Global · {}", info.inclusion.label())
            } else {
                info.inclusion.label().to_owned()
            };
            let right = pill(ui, rect.right() - 6.0, cy, &badge, MUTED.get(), overlay(18)) - 4.0;
            let name = entry.name.strip_suffix(".md").unwrap_or(&entry.name);
            let x = rect.left() + 36.0;
            let g = elided(ui, name, 12.0, TEXT.get(), right - x);
            label(ui, x, cy, g, false);
            let tip = if !info.patterns.is_empty() {
                info.patterns.join(", ")
            } else if !info.description.is_empty() {
                info.description.clone()
            } else {
                entry.path.display().to_string()
            };
            if response.on_hover_text(tip).clicked() {
                *opened = Some(entry.path.clone());
            }
        }
        if self.data.steering.is_empty()
            && dashed_button(ui, t("tutti.add.steering"), true, true, "")
        {
            self.form = Some(Form::new(Section::Steering));
        }
    }

    pub(super) fn skills_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        for entry in &self.data.skills {
            if entry_row(ui, entry, 16.0).clicked() {
                *opened = if entry.is_dir {
                    skill_file(&entry.path)
                } else {
                    Some(entry.path.clone())
                };
            }
        }
        if self.data.skills.is_empty() && dashed_button(ui, t("tutti.add.skills"), true, true, "") {
            self.form = Some(Form::new(Section::Skills));
        }
        if dashed_button(ui, t("skf.import"), false, true, t("skf.importHint")) {
            self.import_skill(opened);
        }
    }

    fn import_skill(&mut self, opened: &mut Option<PathBuf>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let Some(source) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        match skills::import(&project, &source) {
            Ok(file) => {
                self.notices.push((false, t("skf.imported").to_owned()));
                self.refresh();
                *opened = Some(file);
            }
            Err(e) => self.notices.push((true, e)),
        }
    }
}
