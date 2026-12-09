//! Buscar y reemplazar dentro del archivo: un cuadro flotante arriba a la derecha.

use eframe::egui::{
    self, Align, Id, Key, Layout, Modifiers, Rect, RichText, Sense, Stroke, TextEdit, Ui,
    UiBuilder, pos2, vec2,
};

use crate::functions::editor::search::{self, Options};
use crate::i18n::{t, tv};
use crate::ui::glyphs::chevron;
use crate::ui::input;
use crate::ui::theme::{DANGER, LINE, MUTED, SURFACE};

const WIDTH: f32 = 390.0;
/// Hasta aquí se cuentan y resaltan las coincidencias.
const MAX_COUNT: usize = 1000;

#[derive(Default)]
pub struct Find {
    pub options: Options,
    replacement: String,
    pub replace_open: bool,
    /// El campo que debe tomar el teclado: `true`, el de reemplazo.
    pub focus: Option<bool>,
}

/// Lo que se pide al texto, en bytes.
pub enum Step {
    /// Ir a esta coincidencia.
    Go(usize, usize),
    /// El texto cambia y el cursor queda en este byte.
    Replaced(String, usize),
    Close,
}

impl Find {
    /// Las coincidencias en el texto; `Err` si la expresión no vale.
    pub fn matches(&self, text: &str) -> Result<Vec<(usize, usize)>, String> {
        if self.options.query.is_empty() {
            return Ok(Vec::new());
        }
        let re = search::matcher(&self.options)?;
        Ok(search::ranges(&re, text, MAX_COUNT))
    }

    /// Dibuja el cuadro sobre `area`. `selected` es la selección del editor, en bytes.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        text: &str,
        selected: (usize, usize),
    ) -> Option<Step> {
        let width = WIDTH.min(area.width() - 24.0).max(220.0);
        let rect = Rect::from_min_size(
            pos2(area.right() - width - 14.0, area.top() + 4.0),
            vec2(width, 0.0),
        );
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        egui::Frame::NONE
            .fill(SURFACE.get())
            .stroke(Stroke::new(1.0, LINE.get()))
            .corner_radius(8.0)
            .inner_margin(6.0)
            .show(&mut child, |ui| {
                ui.set_width(width - 14.0);
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                self.rows(ui, text, selected)
            })
            .inner
    }

    fn rows(&mut self, ui: &mut Ui, text: &str, selected: (usize, usize)) -> Option<Step> {
        let found = self.matches(text);
        let list = found.as_deref().unwrap_or_default();
        let next = || {
            list.iter()
                .find(|m| m.0 >= selected.1)
                .or(list.first())
                .map(|&(a, b)| Step::Go(a, b))
        };
        let previous = || {
            list.iter()
                .rev()
                .find(|m| m.0 < selected.0)
                .or(list.last())
                .map(|&(a, b)| Step::Go(a, b))
        };
        let mut step = None;
        let query_id = Id::unique("find-query");
        let replace_id = Id::unique("find-replace");

        ui.horizontal(|ui| {
            let (arrow, response) = ui.allocate_exact_size(vec2(18.0, 22.0), Sense::click());
            chevron(ui.painter(), arrow.center(), self.replace_open, MUTED.get());
            let tip = if self.replace_open {
                t("find.hideReplace")
            } else {
                t("find.showReplace")
            };
            if response.on_hover_text(tip).clicked() {
                self.replace_open = !self.replace_open;
            }
            let before = self.options.clone();
            let field = ui.add(
                input::slim(&mut self.options.query, t("find.find"))
                    .id(query_id)
                    .desired_width(ui.available_width() - 215.0),
            );
            input::toggle(
                ui,
                &mut self.options.case_sensitive,
                "Aa",
                t("find.matchCase"),
            );
            input::toggle(ui, &mut self.options.whole_word, "ab", t("find.wholeWord"));
            input::toggle(ui, &mut self.options.regex, ".*", t("find.regex"));

            // Enter deja el campo; se le devuelve el teclado para seguir saltando.
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                step = if ui.input(|i| i.modifiers.shift) {
                    previous()
                } else {
                    next()
                };
                field.request_focus();
            } else if self.options != before {
                // Al escribir se salta a la primera coincidencia desde donde está el cursor.
                step = self.matches(text).ok().and_then(|list| {
                    list.iter()
                        .find(|m| m.0 >= selected.0)
                        .or(list.first())
                        .map(|&(a, b)| Step::Go(a, b))
                });
            }
            if self.focus == Some(false) {
                self.focus = None;
                field.request_focus();
                select_all(ui, query_id, &self.options.query);
            }

            let status = match &found {
                _ if self.options.query.is_empty() => String::new(),
                Err(e) => e.clone(),
                Ok(list) if list.is_empty() => t("find.noResults").to_owned(),
                Ok(list) => {
                    let index = list
                        .iter()
                        .position(|&m| m == selected)
                        .map_or_else(|| "?".to_owned(), |i| (i + 1).to_string());
                    let total = if list.len() >= MAX_COUNT {
                        format!("{MAX_COUNT}+")
                    } else {
                        list.len().to_string()
                    };
                    tv("find.count", &[("i", &index), ("total", &total)])
                }
            };
            let none = !self.options.query.is_empty() && list.is_empty();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button("×")
                    .on_hover_text(t("find.close"))
                    .clicked()
                {
                    step = Some(Step::Close);
                }
                if ui
                    .small_button(RichText::new("↓").monospace())
                    .on_hover_text(t("find.next"))
                    .clicked()
                {
                    step = next();
                }
                if ui
                    .small_button(RichText::new("↑").monospace())
                    .on_hover_text(t("find.prev"))
                    .clicked()
                {
                    step = previous();
                }
                let color = if none { DANGER.get() } else { MUTED.get() };
                ui.add(egui::Label::new(RichText::new(status).size(10.5).color(color)).truncate());
            });
        });

        if !self.replace_open {
            return step;
        }
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            let all_keys = Modifiers::COMMAND | Modifiers::ALT;
            let mut all = ui.input_mut(|i| i.consume_key(all_keys, Key::Enter));
            let field = ui.add(
                TextEdit::singleline(&mut self.replacement)
                    .id(replace_id)
                    .hint_text(t("find.replaceWith"))
                    .frame(input::slim_frame())
                    .desired_width(ui.available_width() - 140.0),
            );
            let mut one = !all && field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if one {
                field.request_focus();
            }
            if self.focus == Some(true) {
                self.focus = None;
                field.request_focus();
            }
            one |= ui
                .small_button(t("find.replaceWith"))
                .on_hover_text(t("find.replaceOne"))
                .clicked();
            all |= ui
                .small_button(t("find.all"))
                .on_hover_text(t("find.replaceAll"))
                .clicked();
            let Ok(re) = search::matcher(&self.options) else {
                return;
            };
            if all && !list.is_empty() {
                let (new, _) = search::replace(&re, &self.options, text, &self.replacement, None);
                step = Some(Step::Replaced(new, selected.0));
            } else if one {
                // Si la selección no es una coincidencia, primero se va a la siguiente.
                if list.contains(&selected) {
                    let (new, _) = search::replace(
                        &re,
                        &self.options,
                        text,
                        &self.replacement,
                        Some(selected.0),
                    );
                    // El cursor queda detrás de lo puesto.
                    let end = (new.len() + selected.1).saturating_sub(text.len());
                    step = Some(Step::Replaced(new, end));
                } else {
                    step = next();
                }
            }
        });
        step
    }
}

fn select_all(ui: &Ui, id: Id, text: &str) {
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(egui::text::CharIndex(0)),
            egui::text::CCursor::new(egui::text::CharIndex(text.chars().count())),
        )));
    state.store(ui.ctx(), id);
}
