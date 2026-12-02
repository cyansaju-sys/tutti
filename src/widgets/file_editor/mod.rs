use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Align2, FontId, Id, Key, KeyboardShortcut, Layout, Modifiers, PointerButton, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, LINE, MUTED, TEXT, overlay};

/// Por encima de este tamaño no se carga el archivo.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const TABS_HEIGHT: f32 = 32.0;
const TAB_HEIGHT: f32 = 22.0;
const CRUMBS_HEIGHT: f32 = 22.0;
const GUTTER: f32 = 44.0;
const FONT_SIZE: f32 = 12.5;

enum Content {
    Text,
    /// Lo que no se puede editar, con el motivo.
    Unsupported(String),
}

/// Un archivo abierto en una pestaña.
struct Doc {
    path: PathBuf,
    content: Content,
    text: String,
    dirty: bool,
    /// Columna con los números de línea; solo se rehace si cambia el número de líneas.
    numbers: String,
    numbered_lines: usize,
    /// Último fallo al guardar.
    error: Option<String>,
}

impl Doc {
    fn load(path: PathBuf) -> Self {
        let mut text = String::new();
        let content = match std::fs::metadata(&path) {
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
        Self {
            path,
            content,
            text,
            dirty: false,
            numbers: String::new(),
            numbered_lines: 0,
            error: None,
        }
    }

    fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn save(&mut self) {
        if !matches!(self.content, Content::Text) {
            return;
        }
        match std::fs::write(&self.path, &self.text) {
            Ok(()) => {
                self.dirty = false;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("No se pudo guardar: {e}")),
        }
    }
}

/// Editor de texto con pestañas: una por archivo abierto, con barra de ruta y guardado con Ctrl+S.
#[derive(Default)]
pub struct FileEditor {
    docs: Vec<Doc>,
    active: usize,
    /// La pestaña extra (la del formulario de creación de Tutti) está en primer plano.
    extra_active: bool,
}

/// Lo que pasó en la fila de pestañas con la pestaña extra.
#[derive(Default)]
pub struct Shown {
    /// Está en primer plano: quien la dibuje debe rellenar el resto del espacio.
    pub extra_active: bool,
    /// Se cerró con su ×.
    pub extra_closed: bool,
}

impl FileEditor {
    pub fn path(&self) -> Option<&Path> {
        self.docs.get(self.active).map(|d| d.path.as_path())
    }

    /// ¿Hay algún archivo con cambios sin guardar?
    pub fn dirty(&self) -> bool {
        self.docs.iter().any(|d| d.dirty)
    }

    /// Nombres de los archivos con cambios sin guardar.
    pub fn dirty_names(&self) -> Vec<String> {
        self.docs
            .iter()
            .filter(|d| d.dirty)
            .map(Doc::name)
            .collect()
    }

    pub fn save_all(&mut self) {
        for d in self.docs.iter_mut().filter(|d| d.dirty) {
            d.save();
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Pone en primer plano la pestaña extra.
    pub fn show_extra(&mut self) {
        self.extra_active = true;
    }

    /// Abre el archivo en una pestaña nueva o activa la que ya lo tenga.
    pub fn open(&mut self, path: PathBuf) {
        self.extra_active = false;
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            self.active = i;
        } else {
            self.docs.push(Doc::load(path));
            self.active = self.docs.len() - 1;
        }
    }

    /// Cierra una pestaña; si tiene cambios, pregunta antes. Devuelve `false` si se cancela.
    fn close(&mut self, index: usize) -> bool {
        let Some(doc) = self.docs.get_mut(index) else {
            return true;
        };
        if doc.dirty {
            let answer = MessageDialog::new()
                .set_level(MessageLevel::Warning)
                .set_title("Cambios sin guardar")
                .set_description(format!("¿Guardar los cambios de «{}»?", doc.name()))
                .set_buttons(MessageButtons::YesNoCancel)
                .show();
            match answer {
                MessageDialogResult::Yes => {
                    doc.save();
                    if doc.dirty {
                        return false; // no se pudo guardar: se queda abierta
                    }
                }
                MessageDialogResult::No => {}
                _ => return false,
            }
        }
        self.docs.remove(index);
        if self.active > index || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
        true
    }

    /// `root` sirve para mostrar la ruta relativa al proyecto. `extra` es el título de una pestaña más
    /// (con su propio contenido), que va al final de la fila.
    pub fn ui(&mut self, ui: &mut Ui, root: Option<&Path>, extra: Option<&str>) -> Shown {
        let mut shown = Shown::default();
        if extra.is_none() {
            self.extra_active = false;
        }
        if self.docs.is_empty() && extra.is_none() {
            let rect = ui.max_rect();
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Selecciona un archivo",
                FontId::proportional(12.0),
                MUTED,
            );
            return shown;
        }

        shown.extra_closed = self.tabs(ui, extra);
        if extra.is_some() && (self.extra_active || self.docs.is_empty()) && !shown.extra_closed {
            shown.extra_active = true;
            return shown;
        }
        let doc = &mut self.docs[self.active];
        Self::crumbs(ui, doc, root);

        if let Content::Unsupported(reason) = &doc.content {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(reason).size(12.0).color(MUTED));
            });
            return shown;
        }

        let save = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        if ui.input_mut(|i| i.consume_shortcut(&save)) {
            doc.save();
        }
        Self::body(ui, doc);
        shown
    }

    /// Fila de pestañas: un carril con fondo suave y la activa levantada dentro, como la app anterior.
    /// Devuelve `true` si se cerró la pestaña extra.
    fn tabs(&mut self, ui: &mut Ui, extra: Option<&str>) -> bool {
        let (row, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), TABS_HEIGHT), Sense::hover());
        ui.painter()
            .hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, LINE));

        let font = FontId::proportional(12.0);
        // Anchos de cada pestaña: icono de cierre + nombre + punto de «sin guardar».
        // Las pestañas: los archivos y, al final, la extra (nombre y si tiene cambios sin guardar).
        let entries: Vec<(String, bool)> = self
            .docs
            .iter()
            .map(|d| (d.name(), d.dirty))
            .chain(extra.map(|e| (e.to_owned(), false)))
            .collect();
        let active_index = if extra.is_some() && (self.extra_active || self.docs.is_empty()) {
            self.docs.len()
        } else {
            self.active
        };
        let widths: Vec<f32> = entries
            .iter()
            .map(|(name, _)| {
                let w = ui
                    .painter()
                    .layout_no_wrap(name.clone(), font.clone(), TEXT)
                    .size()
                    .x;
                (w + 38.0).max(70.0)
            })
            .collect();

        let mut close = None;
        let mut select = None;
        // El carril (pestañas + 2 px de relleno) centrado en vertical, sin contar la línea de abajo.
        let track_h = TAB_HEIGHT + 4.0;
        let cy = (row.top() + row.bottom() - 1.0) / 2.0;
        let inner = Rect::from_min_size(
            pos2(row.left() + 6.0, cy - track_h / 2.0),
            vec2(row.width() - 12.0, track_h),
        );
        let mut tabs_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        ScrollArea::horizontal()
            .id_salt("editor-tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut tabs_ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let total: f32 = widths.iter().sum::<f32>() + 2.0 * widths.len() as f32 + 2.0;
                let (track, _) =
                    ui.allocate_exact_size(vec2(total, TAB_HEIGHT + 4.0), Sense::hover());
                ui.painter().rect_filled(track, 8.0, overlay(13));
                let mut x = track.left() + 2.0;
                for (i, (name, dirty)) in entries.iter().enumerate() {
                    let tab = Rect::from_min_size(
                        pos2(x, track.top() + 2.0),
                        vec2(widths[i], TAB_HEIGHT),
                    );
                    x += widths[i] + 2.0;
                    let active = i == active_index;
                    let response = ui.interact(tab, Id::unique(("editor-tab", i)), Sense::click());
                    let painter = ui.painter();
                    if active {
                        painter.rect_filled(tab, 6.0, ACCENT_BG);
                        painter.rect_stroke(
                            tab,
                            6.0,
                            Stroke::new(1.0, ACCENT.gamma_multiply(0.3)),
                            StrokeKind::Inside,
                        );
                    } else if response.hovered() {
                        painter.rect_filled(tab, 6.0, overlay(13));
                    }
                    let color = if active {
                        ACCENT
                    } else if response.hovered() {
                        TEXT
                    } else {
                        MUTED
                    };
                    painter.text(
                        pos2(tab.left() + 10.0, tab.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        font.clone(),
                        color,
                    );
                    // Cierre (×) o, si hay cambios sin guardar y no se pasa el ratón, un punto.
                    let x_rect = Rect::from_center_size(
                        pos2(tab.right() - 13.0, tab.center().y),
                        vec2(16.0, 16.0),
                    );
                    let x_response =
                        ui.interact(x_rect, Id::unique(("editor-tab-close", i)), Sense::click());
                    if *dirty && !response.hovered() {
                        ui.painter().circle_filled(x_rect.center(), 3.0, color);
                    } else if response.hovered() || active {
                        if x_response.hovered() {
                            ui.painter().rect_filled(x_rect, 4.0, overlay(26));
                        }
                        let c = if x_response.hovered() { DANGER } else { color };
                        let s = Stroke::new(1.2, c);
                        let m = x_rect.center();
                        ui.painter()
                            .line_segment([m + vec2(-3.0, -3.0), m + vec2(3.0, 3.0)], s);
                        ui.painter()
                            .line_segment([m + vec2(-3.0, 3.0), m + vec2(3.0, -3.0)], s);
                    }
                    if x_response.clicked() || response.clicked_by(PointerButton::Middle) {
                        close = Some(i);
                    } else if response.clicked() {
                        select = Some(i);
                    }
                }
            });

        if let Some(i) = select {
            if i == self.docs.len() && extra.is_some() {
                self.extra_active = true;
            } else {
                self.active = i;
                self.extra_active = false;
            }
        }
        if let Some(i) = close {
            if i == self.docs.len() && extra.is_some() {
                return true;
            }
            self.close(i);
        }
        false
    }

    /// Barra con la ruta (carpetas › archivo) y, a la derecha, el lenguaje.
    fn crumbs(ui: &mut Ui, doc: &Doc, root: Option<&Path>) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), CRUMBS_HEIGHT), Sense::hover());
        let p = ui.painter();
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));

        let shown = root
            .and_then(|r| doc.path.strip_prefix(r).ok())
            .unwrap_or(&doc.path);
        let parts: Vec<String> = shown
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let font = FontId::proportional(11.0);
        let mut x = rect.left() + 10.0;
        // Centrado en vertical, sin contar la línea de abajo.
        let y = (rect.top() + rect.bottom() - 1.0) / 2.0;
        for (i, part) in parts.iter().enumerate() {
            let last = i + 1 == parts.len();
            let galley =
                p.layout_no_wrap(part.clone(), font.clone(), if last { TEXT } else { MUTED });
            let w = galley.size().x;
            p.galley(pos2(x, y - galley.size().y / 2.0), galley, TEXT);
            x += w + 4.0;
            if !last {
                // Hueco igual a ambos lados del «›», medido con el ancho real del símbolo.
                let sep = p.layout_no_wrap("›".into(), font.clone(), LINE);
                let sep_w = sep.size().x;
                p.galley(pos2(x, y - sep.size().y / 2.0), sep, LINE);
                x += sep_w + 4.0;
            }
        }

        let right = if let Some(error) = &doc.error {
            error.clone()
        } else {
            language(&doc.path).to_owned()
        };
        let color = if doc.error.is_some() { DANGER } else { MUTED };
        p.text(
            pos2(rect.right() - 12.0, y),
            Align2::RIGHT_CENTER,
            right,
            FontId::proportional(10.0),
            color,
        );
    }

    fn body(ui: &mut Ui, doc: &mut Doc) {
        let lines = doc.text.bytes().filter(|&b| b == b'\n').count() + 1;
        if lines != doc.numbered_lines {
            doc.numbers = (1..=lines)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            doc.numbered_lines = lines;
        }
        let longest = doc.text.lines().map(str::len).max().unwrap_or(0) as f32;
        let font = FontId::monospace(FONT_SIZE);
        let viewport_rows = (ui.available_height() / (FONT_SIZE * 1.2)).ceil() as usize;
        let salt = doc.path.clone();

        ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt(("file-editor", &salt))
            .show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        vec2(GUTTER, 0.0),
                        Layout::top_down(Align::Max),
                        |ui| {
                            ui.set_width(GUTTER);
                            ui.label(
                                RichText::new(&doc.numbers)
                                    .font(font.clone())
                                    .color(MUTED.gamma_multiply(0.6)),
                            );
                        },
                    );
                    ui.add_space(12.0);
                    let width = ui.available_width().max(longest * 7.8 + 48.0);
                    let response = ui.add(
                        TextEdit::multiline(&mut doc.text)
                            .id_salt(("file-text", &salt))
                            .font(font)
                            .text_color(TEXT)
                            .frame(egui::Frame::NONE)
                            .margin(egui::Margin::ZERO)
                            .lock_focus(true)
                            .desired_width(width)
                            .desired_rows(viewport_rows.max(lines)),
                    );
                    if response.changed() {
                        doc.dirty = true;
                        doc.error = None;
                    }
                });
            });
    }
}

/// Nombre del lenguaje según la extensión.
fn language(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("rs") => "Rust",
        Some("ts") => "TypeScript",
        Some("tsx") => "TypeScript JSX",
        Some("js" | "mjs" | "cjs") => "JavaScript",
        Some("jsx") => "JavaScript JSX",
        Some("json" | "jsonc") => "JSON",
        Some("md" | "markdown") => "Markdown",
        Some("toml") => "TOML",
        Some("yml" | "yaml") => "YAML",
        Some("css") => "CSS",
        Some("html" | "htm") => "HTML",
        Some("py") => "Python",
        Some("go") => "Go",
        Some("java") => "Java",
        Some("c" | "h") => "C",
        Some("cpp" | "cc" | "hpp") => "C++",
        Some("sh" | "bash" | "zsh") => "Shell",
        Some("sql") => "SQL",
        Some("svg" | "xml") => "XML",
        _ => "Texto sin formato",
    }
}
