use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Align2, FontId, Key, KeyboardShortcut, Layout, Modifiers, RichText, ScrollArea,
    Sense, Stroke, TextEdit, Ui, pos2, vec2,
};

use crate::theme::{DANGER, LINE, MUTED, TEXT};

/// Por encima de este tamaño no se carga el archivo.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const HEADER_HEIGHT: f32 = 28.0;
const GUTTER: f32 = 44.0;
const FONT_SIZE: f32 = 12.5;

enum Content {
    Empty,
    Text,
    /// Lo que no se puede editar, con el motivo.
    Unsupported(String),
}

/// Editor de texto de un archivo: cabecera con la ruta, números de línea y guardado con Ctrl+S.
pub struct FileEditor {
    path: Option<PathBuf>,
    content: Content,
    text: String,
    dirty: bool,
    /// Columna con los números de línea; solo se rehace si cambia el número de líneas.
    numbers: String,
    numbered_lines: usize,
    /// Último fallo al guardar.
    error: Option<String>,
}

impl Default for FileEditor {
    fn default() -> Self {
        Self {
            path: None,
            content: Content::Empty,
            text: String::new(),
            dirty: false,
            numbers: String::new(),
            numbered_lines: 0,
            error: None,
        }
    }
}

impl FileEditor {
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn open(&mut self, path: PathBuf) {
        let mut text = String::new();
        self.content = match std::fs::metadata(&path) {
            Err(e) => Content::Unsupported(format!("No se pudo leer: {e}")),
            Ok(m) if m.len() > MAX_BYTES => Content::Unsupported(format!(
                "Archivo demasiado grande ({:.1} MB).",
                m.len() as f64 / 1_048_576.0
            )),
            Ok(_) => match std::fs::read(&path) {
                Err(e) => Content::Unsupported(format!("No se pudo leer: {e}")),
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(s) if !s.contains('\0') => {
                        text = s;
                        Content::Text
                    }
                    _ => Content::Unsupported(
                        "Archivo binario o que no es UTF-8: no se puede editar.".into(),
                    ),
                },
            },
        };
        self.text = text;
        self.path = Some(path);
        self.dirty = false;
        self.error = None;
        self.numbered_lines = 0;
    }

    /// Escribe el texto en disco. Si falla, deja el error en la cabecera.
    pub fn save(&mut self) {
        let (Some(path), Content::Text) = (&self.path, &self.content) else {
            return;
        };
        match std::fs::write(path, &self.text) {
            Ok(()) => {
                self.dirty = false;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("No se pudo guardar: {e}")),
        }
    }

    /// `root` sirve para mostrar la ruta relativa al proyecto.
    pub fn ui(&mut self, ui: &mut Ui, root: Option<&Path>) {
        let Some(path) = self.path.clone() else {
            let rect = ui.max_rect();
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Selecciona un archivo",
                FontId::proportional(12.0),
                MUTED,
            );
            return;
        };

        let shown = root
            .and_then(|r| path.strip_prefix(r).ok())
            .unwrap_or(&path)
            .display()
            .to_string();
        self.header(ui, &shown);

        if let Content::Unsupported(reason) = &self.content {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(reason).size(12.0).color(MUTED));
            });
            return;
        }

        let save = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        if ui.input_mut(|i| i.consume_shortcut(&save)) {
            self.save();
        }
        self.body(ui);
    }

    fn header(&self, ui: &mut Ui, shown: &str) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
        let p = ui.painter();
        let galley = p.layout_no_wrap(shown.to_owned(), FontId::proportional(12.0), MUTED);
        let name_right = rect.left() + 14.0 + galley.size().x;
        p.galley(
            pos2(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0),
            galley,
            MUTED,
        );
        if self.dirty {
            p.circle_filled(pos2(name_right + 10.0, rect.center().y), 3.0, TEXT);
        }
        if let Some(error) = &self.error {
            p.text(
                pos2(rect.right() - 14.0, rect.center().y),
                Align2::RIGHT_CENTER,
                error,
                FontId::proportional(12.0),
                DANGER,
            );
        }
        p.hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0, LINE.gamma_multiply(0.5)),
        );
    }

    fn body(&mut self, ui: &mut Ui) {
        let lines = self.text.bytes().filter(|&b| b == b'\n').count() + 1;
        if lines != self.numbered_lines {
            self.numbers = (1..=lines)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            self.numbered_lines = lines;
        }
        let longest = self.text.lines().map(str::len).max().unwrap_or(0) as f32;
        let font = FontId::monospace(FONT_SIZE);
        let viewport_rows = (ui.available_height() / (FONT_SIZE * 1.2)).ceil() as usize;

        ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt("file-editor")
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        vec2(GUTTER, 0.0),
                        Layout::top_down(Align::Max),
                        |ui| {
                            ui.set_width(GUTTER);
                            ui.add_space(0.0);
                            ui.label(
                                RichText::new(&self.numbers)
                                    .font(font.clone())
                                    .color(MUTED.gamma_multiply(0.6)),
                            );
                        },
                    );
                    ui.add_space(12.0);
                    let width = ui.available_width().max(longest * 7.8 + 48.0);
                    let response = ui.add(
                        TextEdit::multiline(&mut self.text)
                            .font(font)
                            .text_color(TEXT)
                            .frame(egui::Frame::NONE)
                            .lock_focus(true)
                            .desired_width(width)
                            .desired_rows(viewport_rows.max(lines)),
                    );
                    if response.changed() {
                        self.dirty = true;
                        self.error = None;
                    }
                });
            });
    }
}
