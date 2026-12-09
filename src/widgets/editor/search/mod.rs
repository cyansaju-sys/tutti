//! El apartado «Buscar» de la barra lateral: texto en todo el proyecto, con reemplazo y filtros.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Key, Rect, RichText, ScrollArea, Sense, Stroke, TextFormat,
    Ui, pos2, text::LayoutJob, vec2,
};

use crate::functions::editor::search::{self, Options, Results};
use crate::i18n::{t, tv};
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, MUTED, TEXT, overlay};
use crate::ui::{icons, input};

const ROW: f32 = 22.0;
/// Respiro antes de buscar mientras se escribe, en segundos.
const DELAY: f64 = 0.25;

/// Lo que el apartado pide a la aplicación.
pub enum Event {
    Open {
        path: PathBuf,
        line: usize,
        col: usize,
        len: usize,
    },
    /// Se reescribieron archivos del disco.
    Replaced,
    Notice {
        error: bool,
        text: String,
    },
}

enum Row {
    File(usize),
    Match(usize, usize),
}

#[derive(Default)]
pub struct SearchPanel {
    root: Option<PathBuf>,
    options: Options,
    replacement: String,
    replace_open: bool,
    filters: bool,
    focus: bool,
    /// Lo último que se mandó buscar.
    searched: Options,
    due: Option<f64>,
    running: Option<Receiver<Result<Results, String>>>,
    results: Option<Result<Results, String>>,
    closed: HashSet<usize>,
    active: Option<(usize, usize)>,
    /// Reemplazo a la espera de que se confirme.
    pending: Option<(Confirm, Vec<PathBuf>, usize)>,
    events: Vec<Event>,
}

impl SearchPanel {
    /// Ctrl+Shift+F (o Ctrl+Shift+H, con el campo de reemplazo).
    pub fn focus(&mut self, replace: bool) {
        self.focus = true;
        self.replace_open |= replace;
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// `dirty` son los archivos abiertos con cambios sin guardar: no se reemplaza en ellos.
    pub fn show(&mut self, ui: &mut Ui, root: Option<&Path>, dirty: &[PathBuf]) {
        if self.root.as_deref() != root {
            *self = Self {
                root: root.map(Path::to_path_buf),
                focus: self.focus,
                replace_open: self.replace_open,
                ..Self::default()
            };
        }
        let Some(root) = root else {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new(t("sr.openProject"))
                        .size(12.0)
                        .color(MUTED.get()),
                );
            });
            return;
        };
        self.poll(ui, root);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                self.fields(ui, dirty);
                self.summary(ui);
            });
        self.list(ui, dirty);
        self.confirm(ui.ctx(), root);
    }

    /// Recoge la búsqueda acabada y lanza la siguiente cuando toca.
    fn poll(&mut self, ui: &Ui, root: &Path) {
        if let Some(running) = &self.running
            && let Ok(results) = running.try_recv()
        {
            self.running = None;
            self.results = Some(results);
            self.closed.clear();
            self.active = None;
        }
        let now = ui.input(|i| i.time);
        if self.options != self.searched {
            self.searched = self.options.clone();
            self.due = Some(now + DELAY);
        }
        let Some(due) = self.due else {
            return;
        };
        if now < due {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(due - now));
            return;
        }
        self.due = None;
        if self.options.query.is_empty() {
            self.running = None;
            self.results = None;
            return;
        }
        let (send, receive) = channel();
        let (root, options, ctx) = (root.to_path_buf(), self.options.clone(), ui.ctx().clone());
        std::thread::spawn(move || {
            let _ = send.send(search::search(&root, &options));
            ctx.request_repaint();
        });
        // Soltar el receptor anterior descarta la respuesta que llegue tarde.
        self.running = Some(receive);
    }

    fn fields(&mut self, ui: &mut Ui, dirty: &[PathBuf]) {
        ui.horizontal_top(|ui| {
            let (arrow, response) = ui.allocate_exact_size(vec2(14.0, 22.0), Sense::click());
            chevron(ui.painter(), arrow.center(), self.replace_open, MUTED.get());
            let tip = if self.replace_open {
                t("sr.hideReplace")
            } else {
                t("sr.showReplace")
            };
            if response.on_hover_text(tip).clicked() {
                self.replace_open = !self.replace_open;
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let field = ui.add(
                        input::slim(&mut self.options.query, t("sr.search"))
                            .id(Id::unique("project-search"))
                            .desired_width(ui.available_width() - 96.0),
                    );
                    if std::mem::take(&mut self.focus) {
                        field.request_focus();
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.options.query.clear();
                    }
                    let o = &mut self.options;
                    input::toggle(ui, &mut o.case_sensitive, "Aa", t("find.matchCase"));
                    input::toggle(ui, &mut o.whole_word, "ab", t("find.wholeWord"));
                    input::toggle(ui, &mut o.regex, ".*", t("find.regex"));
                });
                if self.replace_open {
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            input::slim(&mut self.replacement, t("sr.replace"))
                                .desired_width(ui.available_width() - 96.0),
                        );
                        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        let any = matches!(&self.results, Some(Ok(r)) if !r.files.is_empty());
                        let all = ui
                            .add_enabled(any, egui::Button::new(t("find.all")).small())
                            .on_hover_text(t("sr.replaceAll"))
                            .clicked();
                        if any && (all || enter) {
                            self.ask(ui.ctx(), None, dirty);
                        }
                    });
                }
            });
        });
        let used = !self.options.include.is_empty() || !self.options.exclude.is_empty();
        let label = format!("… {}{}", t("sr.filters"), if used { " •" } else { "" });
        let text = RichText::new(label).size(10.5).color(MUTED.get());
        if ui
            .add(egui::Button::new(text).frame(false))
            .on_hover_text(t("sr.filtersTip"))
            .clicked()
        {
            self.filters = !self.filters;
        }
        if self.filters {
            ui.add(input::slim(&mut self.options.include, t("sr.include")));
            ui.add(input::slim(&mut self.options.exclude, t("sr.exclude")));
        }
    }

    fn summary(&mut self, ui: &mut Ui) {
        let (text, color) = match &self.results {
            Some(Err(e)) => (e.clone(), DANGER.get()),
            Some(Ok(r)) if r.total == 0 => (t("sr.noResults").to_owned(), MUTED.get()),
            Some(Ok(r)) => (
                tv(
                    "sr.results",
                    &[
                        ("total", &r.total.to_string()),
                        ("more", if r.truncated { "+" } else { "" }),
                        ("files", &r.files.len().to_string()),
                    ],
                ),
                MUTED.get(),
            ),
            None if self.running.is_some() => (t("sr.searching").to_owned(), MUTED.get()),
            None => return,
        };
        ui.label(RichText::new(text).size(10.5).color(color));
    }

    fn list(&mut self, ui: &mut Ui, dirty: &[PathBuf]) {
        let Some(Ok(results)) = &self.results else {
            return;
        };
        let mut rows = Vec::new();
        for (i, file) in results.files.iter().enumerate() {
            rows.push(Row::File(i));
            if !self.closed.contains(&i) {
                rows.extend((0..file.matches.len()).map(|j| Row::Match(i, j)));
            }
        }
        let mut toggle = None;
        let mut open = None;
        let mut replace = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("search-results")
            .auto_shrink([false, false])
            .show_rows(ui, ROW, rows.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for row in &rows[range] {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    let y = rect.center().y;
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4.0, overlay(12));
                    }
                    match *row {
                        Row::File(i) => {
                            let file = &results.files[i];
                            let expanded = !self.closed.contains(&i);
                            let at = pos2(rect.left() + 12.0, y);
                            chevron(ui.painter(), at, expanded, MUTED.get());
                            let (folder, name) =
                                file.rel.rsplit_once('/').unwrap_or(("", &file.rel));
                            if let Some(source) = icons::source(name, false, false, false) {
                                egui::Image::new(source).paint_at(
                                    ui,
                                    Rect::from_min_size(
                                        pos2(rect.left() + 22.0, y - 7.0),
                                        vec2(14.0, 14.0),
                                    ),
                                );
                            }
                            let count = ui.painter().text(
                                pos2(rect.right() - 8.0, y),
                                Align2::RIGHT_CENTER,
                                file.matches.len(),
                                FontId::proportional(10.0),
                                MUTED.get(),
                            );
                            let mut right = count.left() - 6.0;
                            let mut on_button = false;
                            if self.replace_open && response.contains_pointer() {
                                let button =
                                    Rect::from_center_size(pos2(right - 9.0, y), vec2(18.0, 18.0));
                                let b = ui.interact(
                                    button,
                                    Id::unique(("search-replace", i)),
                                    Sense::click(),
                                );
                                let color = if b.hovered() {
                                    ACCENT.get()
                                } else {
                                    MUTED.get()
                                };
                                icon_replace(ui.painter(), button.center(), color);
                                on_button = b.hovered();
                                if b.on_hover_text(t("sr.replaceInFile")).clicked() {
                                    replace = Some(i);
                                }
                                right = button.left() - 2.0;
                            }
                            let clip = Rect::from_min_max(rect.min, pos2(right, rect.bottom()));
                            let painter = ui.painter_at(clip);
                            let drawn = painter.text(
                                pos2(rect.left() + 42.0, y),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::proportional(12.0),
                                TEXT.get(),
                            );
                            painter.text(
                                pos2(drawn.right() + 6.0, y),
                                Align2::LEFT_CENTER,
                                folder,
                                FontId::proportional(10.5),
                                MUTED.get(),
                            );
                            if response.clicked() && !on_button {
                                toggle = Some(i);
                            }
                        }
                        Row::Match(i, j) => {
                            let m = &results.files[i].matches[j];
                            if self.active == Some((i, j)) {
                                ui.painter().rect_filled(rect, 4.0, ACCENT_BG.get());
                            }
                            let font = FontId::monospace(11.0);
                            let plain = TextFormat::simple(font.clone(), MUTED.get());
                            let mut found = TextFormat::simple(font, TEXT.get());
                            found.background = ACCENT.get().gamma_multiply(0.3);
                            let mut job = LayoutJob::default();
                            job.append(&m.before, 0.0, plain.clone());
                            job.append(&m.found, 0.0, found);
                            job.append(&m.after, 0.0, plain);
                            let galley = ui.fonts_mut(|f| f.layout_job(job));
                            let at = pos2(rect.left() + 34.0, y - galley.size().y / 2.0);
                            ui.painter_at(rect).galley(at, galley, TEXT.get());
                            if response.clicked() {
                                open = Some((i, j));
                            }
                        }
                    }
                }
            });
        if let Some((i, j)) = open {
            let file = &results.files[i];
            let m = &file.matches[j];
            self.events.push(Event::Open {
                path: file.path.clone(),
                line: m.line,
                col: m.col,
                len: m.len,
            });
            self.active = Some((i, j));
        }
        if let Some(i) = toggle
            && !self.closed.remove(&i)
        {
            self.closed.insert(i);
        }
        if let Some(i) = replace {
            self.ask(ui.ctx(), Some(i), dirty);
        }
    }

    /// Pregunta antes de reemplazar en todos los archivos encontrados o en uno.
    fn ask(&mut self, ctx: &egui::Context, only: Option<usize>, dirty: &[PathBuf]) {
        // Con una búsqueda pendiente, lo que se ve ya no es lo que se reemplazaría.
        if self.due.is_some() || self.running.is_some() {
            return;
        }
        let Some(Ok(results)) = &self.results else {
            return;
        };
        let mut count = 0;
        let mut targets = Vec::new();
        let mut skipped = 0;
        for (i, file) in results.files.iter().enumerate() {
            if only.is_some_and(|o| o != i) {
                continue;
            }
            if dirty.contains(&file.path) {
                skipped += 1;
            } else {
                count += file.matches.len();
                targets.push(file.path.clone());
            }
        }
        if targets.is_empty() {
            self.events.push(Event::Notice {
                error: true,
                text: t("sr.dirty").to_owned(),
            });
            return;
        }
        let word = if targets.len() == 1 {
            "sr.file"
        } else {
            "sr.files"
        };
        let text = tv(
            "sr.confirm",
            &[
                ("count", &count.to_string()),
                ("files", &targets.len().to_string()),
                ("fileWord", t(word)),
                ("text", &self.replacement),
            ],
        );
        let question = Confirm::new(text, t("sr.replace")).danger();
        self.pending = Some((question, targets, skipped));
        ctx.request_repaint();
    }

    fn confirm(&mut self, ctx: &egui::Context, root: &Path) {
        let Some((question, _, _)) = &mut self.pending else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        let Some((_, targets, skipped)) = self.pending.take() else {
            return;
        };
        if answer != Answer::Accept {
            return;
        }
        match search::replace_in_files(root, &self.searched, &self.replacement, &targets) {
            Ok((files, count)) => {
                let word = if files == 1 { "sr.file" } else { "sr.files" };
                let text = tv(
                    "sr.done",
                    &[
                        ("count", &count.to_string()),
                        ("files", &files.to_string()),
                        ("fileWord", t(word)),
                        ("skipped", if skipped > 0 { t("sr.skipped") } else { "" }),
                    ],
                );
                self.events.push(Event::Notice { error: false, text });
                self.events.push(Event::Replaced);
            }
            Err(text) => self.events.push(Event::Notice { error: true, text }),
        }
        self.due = Some(0.0);
        ctx.request_repaint();
    }
}

/// Dos flechas opuestas.
fn icon_replace(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.2, color);
    for side in [-1.0, 1.0] {
        let tip = c + vec2(side * 5.0, side * 2.5);
        p.line_segment([tip, tip - vec2(side * 10.0, 0.0)], stroke);
        for up in [-1.0, 1.0] {
            p.line_segment([tip, tip + vec2(-side * 3.0, up * 3.0)], stroke);
        }
    }
}
