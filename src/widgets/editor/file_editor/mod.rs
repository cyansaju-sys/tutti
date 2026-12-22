mod complete;
mod find;
mod ghost;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::text::{CCursor, CCursorRange, CharIndex, LayoutJob, TextFormat};
use eframe::egui::{
    self, Align, Align2, FontId, Id, Image, Key, Layout, Modifiers, PointerButton, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};

use crate::functions::ai::copilot::Suggestion;
use crate::functions::editor::format;
use crate::functions::editor::highlight::{Highlighter, Span};
use crate::functions::editor::indent;
use crate::functions::editor::lines::{self, Edit};
use crate::functions::editor::problems::Problem;
use crate::functions::git::conflicts::{self, Choice};
use crate::functions::git::diff::{self as git_diff, Row};
use crate::functions::git::history::Commit;
use crate::functions::git::{HunkAction, Mark, ago};
use crate::functions::system::prefs;
use crate::functions::system::session::Session;
use crate::i18n::{t, tv};
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::tab;
use crate::ui::theme::{
    ACCENT, ACCENT_BG, DANGER, GIT_ADDED, GIT_STAGED, LINE, MUTED, OK, SURFACE, TEXT, WARNING,
    overlay,
};
use crate::ui::{code, icons, keys, theme};
use crate::widgets::editor::file_editor::find::{Find, Step};
pub use crate::widgets::editor::file_editor::ghost::Answer as GhostAnswer;
use crate::widgets::editor::file_editor::ghost::Ghost;
use crate::widgets::editor::markdown;
use crate::widgets::features::git::{self as git_widgets, FileInfo};
use crate::widgets::layout::menu;

/// Por encima de este tamaño no se carga el archivo.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Icono del tipo de archivo en cada pestaña.
const TAB_ICON: f32 = 14.0;
const CRUMBS_HEIGHT: f32 = 22.0;
/// Lo que sobra a los lados de los dígitos en la columna de números.
const GUTTER_PAD: f32 = 6.0;
/// Aire entre los números de línea y el código.
const GUTTER_GAP: f32 = 22.0;
/// Aire entre el código y el borde derecho (o el minimapa).
const RIGHT_GAP: f32 = 16.0;
const FONT_SIZE: f32 = prefs::FONT_SIZE;
/// Minimapa: ancho de la columna y tamaño de cada línea y carácter en miniatura.
const MAP_WIDTH: f32 = 84.0;
const MAP_LINE: f32 = 3.0;
const MAP_CHAR: f32 = 1.3;
/// Con el editor más estrecho que esto no se muestra el minimapa.
const MAP_MIN_EDITOR: f32 = 360.0;
/// Línea guía de cada nivel de sangría, en ciclo: amarillo, verde, rosa y azul.
const RAINBOW: [(u8, u8, u8); 4] = [
    (0xff, 0xff, 0x40),
    (0x7f, 0xff, 0x7f),
    (0xff, 0x7f, 0xff),
    (0x4f, 0xec, 0xec),
];
const RAINBOW_ALPHA: f32 = 0.45;

/// Una acción pedida sobre un commit del historial de un archivo.
pub struct LogRequest {
    pub top: PathBuf,
    pub path: String,
    pub commit: Commit,
    pub action: git_widgets::file_log::Action,
}

/// Preparar, quitar o descartar el bloque `index` de una comparación.
pub struct HunkRequest {
    pub source: git_diff::Source,
    pub index: usize,
    pub action: HunkAction,
}

enum Content {
    Text,
    /// Comparación de dos versiones (solo se lee).
    Diff {
        label: String,
        rows: Vec<Row>,
        /// De dónde sale, si se puede actuar sobre sus bloques.
        source: Option<git_diff::Source>,
    },
    /// Los commits que tocaron un archivo.
    FileLog {
        top: PathBuf,
        path: String,
        commits: Vec<Commit>,
        /// Lo escrito en el filtro.
        query: String,
    },
    /// El grafo de commits: lo dibuja la aplicación.
    Graph,
    /// Las novedades: igual, las dibuja la aplicación.
    News,
    /// Las automatizaciones: igual.
    Automations,
    /// Lo que no se puede editar, con el motivo.
    Unsupported(String),
    Image,
}

/// Cómo se ve un Markdown.
#[derive(Clone, Copy, PartialEq)]
enum View {
    Source,
    Preview,
    /// El código a un lado y la vista previa al otro.
    Side,
}

/// Salto pendiente a un tramo del texto, en caracteres.
#[derive(Clone, Copy)]
struct Jump {
    from: usize,
    to: usize,
    /// El teclado pasa al texto.
    focus: bool,
}

/// El byte en el que empieza el carácter `index`.
fn byte_at(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(i, _)| i)
}

/// El carácter que empieza en el byte `at`.
fn char_at(text: &str, at: usize) -> usize {
    text.char_indices().take_while(|(i, _)| *i < at).count()
}

/// El último maquetado del texto: sin cambios, el scroll no vuelve a colorear ni a medir nada.
struct TextLayout {
    text: String,
    scale: f32,
    color: egui::Color32,
    font: FontId,
    /// El ancho al que se parte (infinito sin ajuste de línea).
    wrap: f32,
    galley: Arc<egui::Galley>,
    /// Con ajuste de línea, la columna de números: uno por línea y en blanco en las filas partidas.
    numbers: String,
    /// La altura (dentro del texto) a la que empieza cada línea.
    tops: Vec<f32>,
}

/// Lo que se calcula recorriendo todo el texto: solo se rehace cuando el texto (o el tema) cambia.
struct Derived {
    text: String,
    color: egui::Color32,
    lines: usize,
    longest: f32,
    unit: usize,
    colors: Option<Vec<Span>>,
    conflicts: Vec<conflicts::Conflict>,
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
    /// Desplazamiento vertical pedido desde el minimapa; se aplica al dibujar.
    scroll_to: Option<f32>,
    /// Líneas (desde 1) con error o aviso; `true` si es aviso.
    marks: Vec<(usize, bool)>,
    /// Se guardó y aún no se ha avisado al servidor del lenguaje.
    just_saved: bool,
    /// Nombre de la pestaña cuando no es el del archivo.
    title: Option<String>,
    /// Marcas de git del margen y quién cambió cada línea.
    git: Option<Arc<FileInfo>>,
    /// Conflicto de fusión que se está viendo.
    conflict: usize,
    row_height: f32,
    /// Colores de sintaxis, si se conoce el lenguaje.
    highlighter: Option<Highlighter>,
    layout: Option<TextLayout>,
    derived: Option<Derived>,
    /// Lo que debe bajar (o subir) la vista por una Re Pág / Av Pág.
    page: Option<f32>,
    /// Cuándo se tocó el texto por última vez (para guardar tras una pausa).
    touched: std::time::Instant,
    /// El editor tenía el teclado en el fotograma anterior.
    had_focus: bool,
    /// Dando formato en otro hilo antes de guardar: lo que llega y el texto que se mandó.
    formatting: Option<(std::sync::mpsc::Receiver<String>, String)>,
    /// Solo cambia en los Markdown; el resto es siempre código.
    view: View,
    /// Último fallo al guardar.
    error: Option<String>,
    jump: Option<Jump>,
    /// La última selección del texto, en caracteres.
    selection: (usize, usize),
    /// Las sugerencias junto al cursor.
    complete: complete::Popup,
    /// Dónde está el cursor (en bytes) si se está escribiendo aquí.
    caret: Option<usize>,
}

impl Doc {
    fn load(path: PathBuf) -> Self {
        let mut text = String::new();
        let image = path.extension().is_some_and(|e| {
            let e = e.to_string_lossy().to_lowercase();
            ["png", "jpg", "jpeg", "gif", "webp"].contains(&e.as_str())
        });
        let content = match std::fs::metadata(&path) {
            Ok(m) if image && m.len() <= 8 * MAX_BYTES => Content::Image,
            Err(e) => Content::Unsupported(tv("ed.readFailed", &[("error", &e.to_string())])),
            Ok(m) if m.len() > MAX_BYTES => Content::Unsupported(tv(
                "ed.tooLarge",
                &[("size", &format!("{:.1}", m.len() as f64 / 1_048_576.0))],
            )),
            Ok(_) => match std::fs::read(&path) {
                Err(e) => Content::Unsupported(tv("ed.readFailed", &[("error", &e.to_string())])),
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(s) if !s.contains('\0') => {
                        text = s;
                        Content::Text
                    }
                    _ => Content::Unsupported(t("ed.notText").into()),
                },
            },
        };
        // Los .md se abren en vista previa (si el ajuste lo pide), salvo los vacíos: se abren
        // para escribir.
        let view = if is_markdown(&path) && !text.trim().is_empty() && prefs::md_preview() {
            View::Preview
        } else {
            View::Source
        };
        Self {
            view,
            title: None,
            git: None,
            conflict: 0,
            row_height: FONT_SIZE * 1.2,
            marks: Vec::new(),
            just_saved: false,
            highlighter: Highlighter::for_path(&path),
            layout: None,
            derived: None,
            page: None,
            touched: std::time::Instant::now(),
            had_focus: false,
            formatting: None,
            path,
            content,
            text,
            dirty: false,
            numbers: String::new(),
            numbered_lines: 0,
            jump: None,
            selection: (0, 0),
            scroll_to: None,
            error: None,
            complete: complete::Popup::default(),
            caret: None,
        }
    }

    /// Una pestaña que no es un archivo del disco.
    fn virtual_tab(path: PathBuf, title: String, content: Content) -> Self {
        Self {
            path,
            content,
            title: Some(title),
            git: None,
            conflict: 0,
            row_height: FONT_SIZE * 1.2,
            text: String::new(),
            dirty: false,
            numbers: String::new(),
            numbered_lines: 0,
            jump: None,
            selection: (0, 0),
            scroll_to: None,
            marks: Vec::new(),
            just_saved: false,
            highlighter: None,
            layout: None,
            derived: None,
            page: None,
            touched: std::time::Instant::now(),
            had_focus: false,
            formatting: None,
            view: View::Source,
            error: None,
            complete: complete::Popup::default(),
            caret: None,
        }
    }

    fn is_virtual(&self) -> bool {
        matches!(
            self.content,
            Content::Diff { .. }
                | Content::FileLog { .. }
                | Content::Graph
                | Content::News
                | Content::Automations
        )
    }

    fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn name(&self) -> String {
        self.title.clone().unwrap_or_else(|| self.file_name())
    }

    /// Guarda; con «formatear al guardar», el formato se hace aparte y el guardado llega después.
    fn save(&mut self) {
        if !matches!(self.content, Content::Text) || self.formatting.is_some() {
            return;
        }
        if prefs::editor_prefs().format_on_save {
            let (tx, rx) = std::sync::mpsc::channel();
            let (path, text) = (self.path.clone(), self.text.clone());
            std::thread::spawn(move || {
                let _ = tx.send(format::format(&path, &text));
            });
            self.formatting = Some((rx, self.text.clone()));
            return;
        }
        self.write();
    }

    /// Recoge el texto con formato, si ya está, y guarda. Devuelve si sigue esperándolo.
    fn poll_format(&mut self, ctx: &egui::Context) {
        let Some((rx, sent)) = &self.formatting else {
            return;
        };
        match rx.try_recv() {
            Ok(formatted) => {
                // Si se siguió escribiendo mientras tanto, se guarda lo que hay sin pisarlo.
                if self.text == *sent {
                    self.text = formatted;
                }
                self.formatting = None;
                self.write();
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.formatting = None;
                self.write();
            }
        }
    }

    fn write(&mut self) {
        match std::fs::write(&self.path, &self.text) {
            Ok(()) => {
                self.dirty = false;
                self.just_saved = true;
                self.error = None;
            }
            Err(e) => self.error = Some(tv("ed.saveError", &[("error", &e.to_string())])),
        }
    }
}

/// Editor de texto con pestañas: una por archivo abierto, con barra de ruta y guardado con Ctrl+S.
#[derive(Default)]
pub struct FileEditor {
    /// El editor ocupa todo el hueco: el chat se esconde.
    pub maximized: bool,
    /// Hay un chat de agente al lado: solo entonces tiene sentido agrandar el editor.
    pub agent_mode: bool,
    docs: Vec<Doc>,
    active: usize,
    /// La pestaña extra (la del formulario de creación de Tutti) está en primer plano.
    extra_active: bool,
    /// Se acaba de abrir algo: quien tenga otra cosa delante debe cederle el sitio.
    opened: bool,
    /// El cuadro de buscar en el archivo (Ctrl+F), si está abierto.
    find: Option<Find>,
    /// Archivo cuyo historial se pidió desde la barra; lo recoge la aplicación.
    history_request: Option<PathBuf>,
    /// Lo que se pidió en un historial de archivo; lo recoge la aplicación.
    log_request: Option<LogRequest>,
    /// Bloque de una comparación sobre el que se pidió actuar; lo recoge la aplicación.
    hunk: Option<HunkRequest>,
    /// Archivo con cambios que se quiere cerrar, y la pregunta.
    closing: Option<(PathBuf, Confirm)>,
    /// Archivo que se quiere devolver a lo guardado en disco, y la pregunta.
    reverting: Option<(PathBuf, Confirm)>,
    /// Solo lectura: se puede seleccionar y copiar, pero no cambiar nada.
    pub read_only: bool,
    /// Se pidió desde el menú del texto enviar la selección al agente.
    send_selection: bool,
    /// La sugerencia de Copilot.
    ghost: Ghost,
}

/// Lo que pasó en la fila de pestañas con la pestaña extra.
#[derive(Default)]
pub struct Shown {
    /// Está en primer plano: quien la dibuje debe rellenar el resto del espacio.
    pub extra_active: bool,
    /// Se cerró con su ×.
    pub extra_closed: bool,
    /// Delante está el grafo de commits: hay que dibujarlo en el resto del espacio.
    pub graph_active: bool,
    /// Delante están las novedades: igual.
    pub news_active: bool,
    /// Delante están las automatizaciones: igual.
    pub automations_active: bool,
}

impl FileEditor {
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

    /// Archivos de texto abiertos, con su contenido actual.
    pub fn texts(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.docs
            .iter()
            .filter(|d| matches!(d.content, Content::Text))
            .map(|d| (d.path.as_path(), d.text.as_str()))
    }

    /// Los archivos guardados desde la última vez que se preguntó.
    pub fn take_saved(&mut self) -> Vec<PathBuf> {
        self.docs
            .iter_mut()
            .filter_map(|d| std::mem::take(&mut d.just_saved).then(|| d.path.clone()))
            .collect()
    }

    /// Marca en cada archivo las líneas con problemas.
    pub fn set_problems(&mut self, problems: &[Problem]) {
        for d in &mut self.docs {
            d.marks = problems
                .iter()
                .filter(|p| p.path == d.path)
                .filter_map(|p| Some((p.line?, p.warning)))
                .collect();
        }
    }

    /// Relee del disco lo que no tiene cambios sin guardar; cierra lo que ya no existe.
    pub fn reload_clean(&mut self) {
        let active = self
            .docs
            .get(self.active)
            .map(|d| (d.path.clone(), d.title.clone()));
        self.docs
            .retain(|d| d.dirty || d.is_virtual() || d.path.exists());
        for d in self.docs.iter_mut().filter(|d| !d.dirty && !d.is_virtual()) {
            let view = d.view;
            *d = Doc::load(std::mem::take(&mut d.path));
            d.view = view;
        }
        self.active = active
            .and_then(|(path, title)| {
                self.docs
                    .iter()
                    .position(|d| d.path == path && d.title == title)
            })
            .unwrap_or(0);
    }

    /// Las pestañas siguen a su archivo cuando se renombra o se mueve (él o una carpeta que lo contiene).
    pub fn rename_paths(&mut self, from: &Path, to: &Path) {
        for doc in &mut self.docs {
            let Ok(rest) = doc.path.strip_prefix(from) else {
                continue;
            };
            doc.path = if rest.as_os_str().is_empty() {
                to.to_path_buf()
            } else {
                to.join(rest)
            };
            if !doc.is_virtual() {
                doc.highlighter = Highlighter::for_path(&doc.path);
                doc.git = None;
            }
        }
    }

    /// Cierra lo que se borró. Con cambios sin guardar se queda abierto, para no perderlos.
    pub fn drop_paths(&mut self, removed: &Path) {
        let gone = |d: &Doc| !d.dirty && !d.is_virtual() && d.path.starts_with(removed);
        while let Some(index) = self.docs.iter().position(gone) {
            self.remove(index);
        }
    }

    /// Ni archivos ni vistas abiertas.
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// ¿Delante hay alguna pestaña?
    pub fn has_tab(&self) -> bool {
        !self.docs.is_empty() && !self.extra_active
    }

    pub fn save_active(&mut self) {
        if let Some(doc) = self.docs.get_mut(self.active) {
            doc.save();
        }
    }

    pub fn close_active(&mut self, ctx: &egui::Context) {
        self.close(ctx, self.active);
    }

    /// Vuelve a lo guardado en disco; con cambios, antes pregunta.
    pub fn revert_active(&mut self, ctx: &egui::Context) {
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        if !matches!(doc.content, Content::Text) {
            return;
        }
        if !doc.dirty {
            return self.reload(self.active);
        }
        let message = tv("title.file.revertAsk", &[("title", &doc.name())]);
        let question = Confirm::new(message, t("title.file.revertYes")).danger();
        self.reverting = Some((doc.path.clone(), question));
        ctx.request_repaint();
    }

    fn reload(&mut self, index: usize) {
        let doc = &mut self.docs[index];
        let view = doc.view;
        *doc = Doc::load(std::mem::take(&mut doc.path));
        doc.view = view;
    }

    fn reverting_dialog(&mut self, ctx: &egui::Context) {
        let Some((_, question)) = &mut self.reverting else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        let Some((path, _)) = self.reverting.take() else {
            return;
        };
        let found = self
            .docs
            .iter()
            .position(|d| d.path == path && !d.is_virtual());
        if let Some(index) = found
            && answer == Answer::Accept
        {
            self.reload(index);
        }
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
        self.opened = true;
    }

    /// Abre el archivo en una pestaña nueva o activa la que ya lo tenga.
    pub fn open(&mut self, path: PathBuf) {
        self.extra_active = false;
        self.opened = true;
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path == path && !d.is_virtual())
        {
            self.active = i;
        } else {
            self.docs.push(Doc::load(path));
            self.active = self.docs.len() - 1;
        }
    }

    /// Pasa el teclado al texto del archivo de delante, sin mover la selección.
    pub fn focus_active(&mut self) {
        if let Some(doc) = self.docs.get_mut(self.active) {
            let (from, to) = doc.selection;
            doc.jump = Some(Jump {
                from,
                to,
                focus: true,
            });
        }
    }

    /// Abre el archivo y selecciona `len` caracteres desde esa línea (desde 1) y columna.
    pub fn open_at(&mut self, path: PathBuf, line: usize, col: usize, len: usize) {
        self.open(path);
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        let before: usize = doc
            .text
            .split_inclusive('\n')
            .take(line.saturating_sub(1))
            .map(|l| l.chars().count())
            .sum();
        let from = before + col;
        doc.view = View::Source;
        doc.jump = Some(Jump {
            from,
            to: from + len,
            focus: true,
        });
    }

    /// Los archivos abiertos y el que está delante, para recordarlos.
    pub fn session(&self) -> Session {
        let real = |d: &&Doc| !d.is_virtual();
        Session {
            files: self
                .docs
                .iter()
                .filter(real)
                .map(|d| d.path.clone())
                .collect(),
            active: self
                .docs
                .get(self.active)
                .filter(real)
                .map(|d| d.path.clone()),
        }
    }

    /// Reabre lo recordado que siga existiendo, sin ponerlo por delante de nada.
    pub fn restore(&mut self, session: &Session) {
        let was_opened = self.opened;
        for path in session.files.iter().filter(|p| p.is_file()) {
            self.open(path.clone());
        }
        if let Some(active) = &session.active
            && let Some(i) = self.docs.iter().position(|d| &d.path == active)
        {
            self.active = i;
        }
        self.opened = was_opened;
    }

    /// El archivo de texto activo, las líneas de la selección (desde 1) y su texto. Sin nada
    /// seleccionado, la línea del cursor.
    pub fn selection(&self) -> Option<(PathBuf, (usize, usize), String)> {
        let doc = self.docs.get(self.active)?;
        if !matches!(doc.content, Content::Text) || doc.is_virtual() {
            return None;
        }
        let (from, to) = doc.selection;
        let (from, to) = (byte_at(&doc.text, from), byte_at(&doc.text, to));
        let line_of = |at: usize| doc.text[..at].matches('\n').count() + 1;
        let first = line_of(from);
        // Una selección que acaba justo tras un salto no incluye la línea siguiente.
        let end = if to > from && doc.text[..to].ends_with('\n') {
            to - 1
        } else {
            to
        };
        let last = line_of(end).max(first);
        let code = if from == to {
            doc.text
                .lines()
                .nth(first - 1)
                .unwrap_or_default()
                .to_owned()
        } else {
            doc.text[from..to].to_owned()
        };
        Some((doc.path.clone(), (first, last), code))
    }

    /// El archivo de texto activo.
    pub fn active_file(&self) -> Option<&Path> {
        let doc = self.docs.get(self.active)?;
        if !matches!(doc.content, Content::Text) || doc.is_virtual() {
            return None;
        }
        Some(&doc.path)
    }

    /// Las líneas (primera y última, desde 1) que abarca la selección del archivo activo y la selección misma (para
    /// reconocerla). `None` si no hay nada seleccionado.
    pub fn selected_lines(&self) -> Option<((usize, usize), (usize, usize))> {
        let doc = self.docs.get(self.active)?;
        let (from, to) = doc.selection;
        if from == to || !matches!(doc.content, Content::Text) || doc.is_virtual() {
            return None;
        }
        let (a, b) = (
            byte_at(&doc.text, from.min(to)),
            byte_at(&doc.text, from.max(to)),
        );
        let end = if doc.text[..b].ends_with('\n') && b > a {
            b - 1
        } else {
            b
        };
        let first = doc.text[..a].matches('\n').count() + 1;
        let last = first + doc.text[a..end].matches('\n').count();
        Some(((first, last), (from, to)))
    }

    /// El archivo en el que se está escribiendo, su texto y el cursor en bytes.
    pub fn caret(&self) -> Option<(&Path, &str, usize)> {
        let doc = self.docs.get(self.active)?;
        // Buscar y reemplazar pudo cambiar el texto después de anotar el cursor.
        let caret = doc.caret.filter(|&at| doc.text.is_char_boundary(at))?;
        Some((&doc.path, &doc.text, caret))
    }

    /// La sugerencia que se puede pintar en el cursor. Devuelve si es otra.
    pub fn set_suggestion(&mut self, suggestion: Option<&Suggestion>) -> bool {
        let changed = self.ghost.suggestion.as_ref() != suggestion;
        if changed {
            self.ghost.suggestion = suggestion.cloned();
        }
        changed
    }

    pub fn suggestion_visible(&self) -> bool {
        self.ghost.visible
    }

    pub fn take_suggestion_answer(&mut self) -> Option<GhostAnswer> {
        self.ghost.answer.take()
    }

    pub fn take_send_selection(&mut self) -> bool {
        std::mem::take(&mut self.send_selection)
    }

    /// Si desde la última vez se abrió algo.
    pub fn take_opened(&mut self) -> bool {
        std::mem::take(&mut self.opened)
    }

    /// Los archivos con cambios sin guardar.
    pub fn dirty_paths(&self) -> Vec<PathBuf> {
        self.docs
            .iter()
            .filter(|d| d.dirty)
            .map(|d| d.path.clone())
            .collect()
    }

    /// Ctrl+F y Ctrl+H abren el cuadro; Escape lo cierra.
    fn find_shortcuts(&mut self, ctx: &egui::Context) {
        let press = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        let replace = press(Modifiers::COMMAND, Key::H);
        if replace || press(Modifiers::COMMAND, Key::F) {
            let Some(doc) = self.docs.get_mut(self.active) else {
                return;
            };
            doc.view = if doc.view == View::Preview {
                View::Source
            } else {
                doc.view
            };
            let find = self.find.get_or_insert_default();
            find.replace_open |= replace;
            // Lo seleccionado, si es de una sola línea, es lo que se busca.
            let (a, b) = doc.selection;
            let selected = &doc.text[byte_at(&doc.text, a)..byte_at(&doc.text, b)];
            if !selected.is_empty() && !selected.contains('\n') {
                find.options.query = selected.to_owned();
            }
            find.focus = Some(replace && !find.options.query.is_empty());
        } else if self.find.is_some()
            && ctx.memory(|m| m.top_modal_layer().is_none())
            && press(Modifiers::NONE, Key::Escape)
        {
            self.find = None;
            if let Some(doc) = self.docs.get_mut(self.active) {
                let (from, to) = doc.selection;
                doc.jump = Some(Jump {
                    from,
                    to,
                    focus: true,
                });
            }
        }
    }

    fn open_virtual(&mut self, doc: Doc) {
        self.extra_active = false;
        self.opened = true;
        let same = |d: &Doc| d.is_virtual() && d.path == doc.path && d.title == doc.title;
        match self.docs.iter().position(same) {
            Some(i) => {
                self.docs[i] = doc;
                self.active = i;
            }
            None => {
                self.docs.push(doc);
                self.active = self.docs.len() - 1;
            }
        }
    }

    pub fn open_diff(
        &mut self,
        path: PathBuf,
        label: String,
        before: &str,
        after: &str,
        source: Option<git_diff::Source>,
    ) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let content = Content::Diff {
            rows: git_diff::rows(before, after),
            label: label.clone(),
            source,
        };
        self.open_virtual(Doc::virtual_tab(path, format!("{name} ({label})"), content));
    }

    /// El bloque que se pidió preparar, quitar o descartar, si lo hubo.
    pub fn take_hunk(&mut self) -> Option<HunkRequest> {
        self.hunk.take()
    }

    pub fn open_file_log(&mut self, top: PathBuf, path: String, commits: Vec<Commit>) {
        let name = Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let title = format!("{name} ({})", t("git.fileLog"));
        let content = Content::FileLog {
            top: top.clone(),
            path: path.clone(),
            commits,
            query: String::new(),
        };
        self.open_virtual(Doc::virtual_tab(top.join(path), title, content));
    }

    /// El archivo del que se pidió el historial con el reloj, si se pidió.
    pub fn take_history_request(&mut self) -> Option<PathBuf> {
        self.history_request.take()
    }

    /// La acción pedida en un historial de archivo, si la hubo.
    pub fn take_log_request(&mut self) -> Option<LogRequest> {
        self.log_request.take()
    }

    pub fn open_graph(&mut self) {
        let path = PathBuf::from("Commits");
        self.open_virtual(Doc::virtual_tab(path, "Commits".into(), Content::Graph));
    }

    pub fn open_news(&mut self) {
        let path = PathBuf::from("news:changelog");
        let title = t("dlg.news").to_owned();
        self.open_virtual(Doc::virtual_tab(path, title, Content::News));
    }

    /// ¿Delante está la pestaña de automatizaciones? Ocupa todo el ancho: el chat se oculta.
    pub fn automations_front(&self) -> bool {
        !self.extra_active
            && self
                .docs
                .get(self.active)
                .is_some_and(|d| matches!(d.content, Content::Automations))
    }

    /// Cierra la pestaña de automatizaciones, si está abierta.
    pub fn close_automations(&mut self) {
        if let Some(at) = self
            .docs
            .iter()
            .position(|d| matches!(d.content, Content::Automations))
        {
            self.remove(at);
        }
    }

    pub fn open_automations(&mut self) {
        let path = PathBuf::from("automations:list");
        let title = t("auto.title").to_owned();
        self.open_virtual(Doc::virtual_tab(path, title, Content::Automations));
    }

    /// El archivo de texto que se está viendo.
    pub fn text_path(&self) -> Option<&Path> {
        let doc = self.docs.get(self.active)?;
        (matches!(doc.content, Content::Text) && !self.extra_active).then_some(&doc.path)
    }

    pub fn set_git(&mut self, info: Option<Arc<FileInfo>>) {
        if let Some(doc) = self.docs.get_mut(self.active) {
            doc.git = info;
        }
    }

    /// Cierra una pestaña; si tiene cambios, antes pregunta qué hacer con ellos.
    fn close(&mut self, ctx: &egui::Context, index: usize) {
        let Some(doc) = self.docs.get(index) else {
            return;
        };
        if !doc.dirty {
            return self.remove(index);
        }
        let question = Confirm::new(tv("ed.saveAsk", &[("name", &doc.name())]), t("us.save"))
            .title(t("pb.unsaved"))
            .alternative(t("pb.dontSave"));
        self.closing = Some((doc.path.clone(), question));
        ctx.request_repaint();
    }

    fn remove(&mut self, index: usize) {
        self.docs.remove(index);
        if self.active > index || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    fn closing_dialog(&mut self, ctx: &egui::Context) {
        let Some((_, question)) = &mut self.closing else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        let Some((path, _)) = self.closing.take() else {
            return;
        };
        let found = self
            .docs
            .iter()
            .position(|d| d.path == path && !d.is_virtual());
        let Some(index) = found else {
            return;
        };
        match answer {
            Answer::Accept => {
                self.docs[index].save();
                if !self.docs[index].dirty {
                    self.remove(index); // si no se pudo guardar, se queda abierta
                }
            }
            Answer::Alternative => self.remove(index),
            Answer::Cancel => {}
        }
    }

    /// `root` sirve para mostrar la ruta relativa al proyecto. `extra` es el título de una pestaña más
    /// (con su propio contenido), que va al final de la fila. `shortcuts` es falso cuando el teclado es
    /// de otro (la terminal usa Ctrl+W para borrar una palabra).
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        root: Option<&Path>,
        extra: Option<&str>,
        shortcuts: bool,
    ) -> Shown {
        let mut shown = Shown::default();
        self.ghost.visible = false;
        for doc in &mut self.docs {
            doc.caret = None;
            doc.poll_format(ui.ctx());
        }
        self.closing_dialog(ui.ctx());
        self.reverting_dialog(ui.ctx());
        if extra.is_none() {
            self.extra_active = false;
        }
        // Ctrl+W cierra la pestaña en primer plano. Se consume antes de dibujar el texto, que si no
        // lo toma como «borrar palabra».
        if shortcuts && keys::take(ui.ctx(), "closeTab") {
            if extra.is_some() && (self.extra_active || self.docs.is_empty()) {
                shown.extra_closed = true;
                return shown;
            }
            self.close(ui.ctx(), self.active);
        }
        if self.docs.is_empty() && extra.is_none() {
            let rect = ui.max_rect();
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                t("ed.pick"),
                FontId::proportional(12.0),
                MUTED.get(),
            );
            return shown;
        }

        shown.extra_closed = self.tabs(ui, extra);
        if extra.is_some() && (self.extra_active || self.docs.is_empty()) && !shown.extra_closed {
            shown.extra_active = true;
            return shown;
        }
        // La × de la última pestaña acaba de dejar la lista vacía: no queda nada que dibujar.
        if self.docs.is_empty() {
            return shown;
        }
        if shortcuts && matches!(self.docs[self.active].content, Content::Text) {
            self.find_shortcuts(ui.ctx());
        }
        let doc = &mut self.docs[self.active];
        if matches!(doc.content, Content::Graph) {
            shown.graph_active = true;
            return shown;
        }
        if matches!(doc.content, Content::News) {
            shown.news_active = true;
            return shown;
        }
        if matches!(doc.content, Content::Automations) {
            shown.automations_active = true;
            return shown;
        }
        Self::crumbs(ui, doc, root);
        if let Content::FileLog {
            top,
            path,
            commits,
            query,
        } = &mut doc.content
        {
            if let Some((n, action)) = git_widgets::file_log::show(ui, commits, query) {
                self.log_request = commits.get(n).map(|commit| LogRequest {
                    top: top.clone(),
                    path: path.clone(),
                    commit: commit.clone(),
                    action,
                });
            }
            return shown;
        }
        if let Content::Diff {
            label,
            rows,
            source,
        } = &doc.content
        {
            let actions: &[HunkAction] = match source {
                Some(s) if s.staged => &[HunkAction::Unstage],
                Some(_) => &[HunkAction::Stage, HunkAction::Discard],
                None => &[],
            };
            if let Some((index, action)) = git_widgets::diff::show(ui, rows, label, actions)
                && let Some(source) = source
            {
                self.hunk = Some(HunkRequest {
                    source: source.clone(),
                    index,
                    action,
                });
            }
            return shown;
        }

        if matches!(doc.content, Content::Image) {
            // Ajustada al hueco, sin ampliarla.
            let uri = format!("file://{}", doc.path.display());
            ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.add(Image::from_uri(uri).max_size(ui.available_size() - vec2(24.0, 24.0)));
                });
            });
            return shown;
        }

        if let Content::Unsupported(reason) = &doc.content {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(reason).size(12.0).color(MUTED.get()));
            });
            return shown;
        }

        if keys::take(ui.ctx(), "save") {
            doc.save();
        }
        let folder = doc.path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let folder = folder.as_path();
        if doc.view != View::Preview {
            conflict_bar(ui, doc);
        }
        match doc.view {
            View::Source => Self::body(
                ui,
                doc,
                &mut self.find,
                self.read_only,
                &mut self.send_selection,
                &mut self.ghost,
            ),
            View::Preview => {
                ui.push_id(&doc.path, |ui| markdown::show(ui, &doc.text, folder));
            }
            View::Side => {
                let area = ui.available_rect_before_wrap();
                let (left, right) = area.split_left_right_at_x(area.center().x);
                let child = |ui: &mut Ui, rect| {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    child.set_clip_rect(rect.intersect(ui.clip_rect()));
                    child
                };
                Self::body(
                    &mut child(ui, left),
                    doc,
                    &mut self.find,
                    self.read_only,
                    &mut self.send_selection,
                    &mut self.ghost,
                );
                let mut preview = child(ui, right);
                preview.push_id(&doc.path, |ui| markdown::show(ui, &doc.text, folder));
                ui.painter()
                    .vline(right.left(), right.y_range(), Stroke::new(1.0, LINE.get()));
            }
        }
        shown
    }

    /// Fila de pestañas, con el aspecto de `ui::tab`.
    /// Devuelve `true` si se cerró la pestaña extra.
    /// El botón de agrandar (o devolver al tamaño de antes) al final de la fila de pestañas.
    /// El reloj: abre el historial del archivo que se está viendo. `slot` cuenta desde la derecha.
    fn history_button(&mut self, ui: &mut Ui, row: Rect, slot: f32, path: &Path) {
        let rect = Rect::from_center_size(
            pos2(row.right() - 18.0 - slot, row.bottom() - tab::HEIGHT / 2.0),
            vec2(22.0, 22.0),
        );
        let response = ui.interact(rect, Id::unique("editor-history"), Sense::click());
        let color = if response.hovered() {
            ui.painter().rect_filled(rect, 6.0, overlay(18));
            TEXT.get()
        } else {
            MUTED.get()
        };
        let (p, c) = (ui.painter(), rect.center());
        let stroke = Stroke::new(1.2, color);
        p.circle_stroke(c, 6.0, stroke);
        p.line_segment([c, c + vec2(0.0, -3.5)], stroke);
        p.line_segment([c, c + vec2(2.8, 1.5)], stroke);
        if response.on_hover_text(t("fs.history")).clicked() {
            self.history_request = Some(path.to_path_buf());
        }
    }

    fn maximize_button(&mut self, ui: &mut Ui, row: Rect) {
        let rect = Rect::from_center_size(
            pos2(row.right() - 18.0, row.bottom() - tab::HEIGHT / 2.0),
            vec2(22.0, 22.0),
        );
        let response = ui.interact(rect, Id::unique("editor-maximize"), Sense::click());
        let color = if response.hovered() {
            ui.painter().rect_filled(rect, 6.0, overlay(18));
            TEXT.get()
        } else {
            MUTED.get()
        };
        crate::ui::glyphs::expand(ui.painter(), rect.center(), self.maximized, color);
        let tip = t(if self.maximized {
            "ed.restore"
        } else {
            "ed.maximize"
        });
        if response.on_hover_text(tip).clicked() {
            self.maximized = !self.maximized;
        }
    }

    fn tabs(&mut self, ui: &mut Ui, extra: Option<&str>) -> bool {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), tab::BAR), Sense::hover());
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
        // La pestaña extra no es un archivo: va sin icono.
        let files = self.docs.len();
        let icon_space = |i: usize| if i < files { TAB_ICON + 5.0 } else { 0.0 };
        let widths: Vec<f32> = entries
            .iter()
            .enumerate()
            .map(|(i, (name, _))| {
                let w = ui
                    .painter()
                    .layout_no_wrap(name.clone(), font.clone(), TEXT.get())
                    .size()
                    .x;
                (w + 38.0 + icon_space(i)).max(70.0)
            })
            .collect();

        // El icono sale del nombre del archivo, aunque la pestaña se titule de otra forma.
        let icon_names: Vec<String> = self.docs.iter().map(Doc::file_name).collect();
        let mut close = None;
        let mut select = None;
        tab::bar(ui.painter(), row, tab::CARD_TOP);
        // El reloj solo sale con un archivo de texto delante; el de agrandar, en modo agente.
        let file = self
            .text_path()
            .filter(|_| extra.is_none() || !self.extra_active)
            .map(Path::to_path_buf);
        let slots = usize::from(self.agent_mode) + usize::from(file.is_some());
        // Pegadas a la línea de abajo.
        let inner = Rect::from_min_max(
            pos2(row.left(), row.bottom() - tab::HEIGHT),
            pos2(row.right() - 34.0 * slots as f32, row.bottom()),
        );
        if self.agent_mode {
            self.maximize_button(ui, row);
        }
        if let Some(path) = file {
            let slot = if self.agent_mode { 28.0 } else { 0.0 };
            self.history_button(ui, row, slot, &path);
        }
        let mut tabs_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        ScrollArea::horizontal()
            .id_salt("editor-tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut tabs_ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let total: f32 = widths.iter().sum();
                let (track, _) = ui.allocate_exact_size(vec2(total, tab::HEIGHT), Sense::hover());
                let mut x = track.left();
                let mut strip = tab::Strip::default();
                for (i, (name, dirty)) in entries.iter().enumerate() {
                    let pill =
                        Rect::from_min_size(pos2(x, track.top()), vec2(widths[i], tab::HEIGHT));
                    x += widths[i];
                    let active = i == active_index;
                    let response = ui.interact(pill, Id::unique(("editor-tab", i)), Sense::click());
                    let painter = ui.painter();
                    strip.paint(painter, pill, SURFACE.get(), active, response.hovered());
                    let color = if active || response.hovered() {
                        TEXT.get()
                    } else {
                        MUTED.get()
                    };
                    painter.text(
                        pos2(pill.left() + 10.0 + icon_space(i), pill.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        font.clone(),
                        color,
                    );
                    if i < files
                        && let Some(src) = icons::source(&icon_names[i], false, false, false)
                    {
                        let icon = Rect::from_min_size(
                            pos2(pill.left() + 8.0, pill.center().y - TAB_ICON / 2.0),
                            vec2(TAB_ICON, TAB_ICON),
                        );
                        Image::new(src)
                            .fit_to_exact_size(icon.size())
                            .paint_at(ui, icon);
                    }
                    // Cierre (×) o, si hay cambios sin guardar y no se pasa el ratón, un punto.
                    let x_rect = Rect::from_center_size(
                        pos2(pill.right() - 13.0, pill.center().y),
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
                        let c = if x_response.hovered() {
                            DANGER.get()
                        } else {
                            color
                        };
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
            self.close(ui.ctx(), i);
        }
        false
    }

    /// Barra con la ruta (carpetas › archivo) y, a la derecha, el lenguaje.
    fn crumbs(ui: &mut Ui, doc: &mut Doc, root: Option<&Path>) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), CRUMBS_HEIGHT), Sense::hover());
        let p = ui.painter();
        p.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, LINE.get()),
        );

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
            let galley = p.layout_no_wrap(
                part.clone(),
                font.clone(),
                if last { TEXT.get() } else { MUTED.get() },
            );
            let w = galley.size().x;
            p.galley(pos2(x, y - galley.size().y / 2.0), galley, TEXT.get());
            x += w + 4.0;
            if !last {
                // Hueco igual a ambos lados del «›», medido con el ancho real del símbolo.
                let sep = p.layout_no_wrap("›".into(), font.clone(), LINE.get());
                let sep_w = sep.size().x;
                p.galley(pos2(x, y - sep.size().y / 2.0), sep, LINE.get());
                x += sep_w + 4.0;
            }
        }

        let right = if let Some(error) = &doc.error {
            error.clone()
        } else {
            language(&doc.path).to_owned()
        };
        let color = if doc.error.is_some() {
            DANGER.get()
        } else {
            MUTED.get()
        };
        let label = p.text(
            pos2(rect.right() - 12.0, y),
            Align2::RIGHT_CENTER,
            right,
            FontId::proportional(10.0),
            color,
        );
        if is_markdown(&doc.path) && matches!(doc.content, Content::Text) {
            view_buttons(ui, pos2(label.left() - 8.0, y), &mut doc.view);
        }
    }

    fn body(
        ui: &mut Ui,
        doc: &mut Doc,
        find: &mut Option<Find>,
        read_only: bool,
        send: &mut bool,
        ghost: &mut Ghost,
    ) {
        let editor = prefs::editor_prefs();
        let size = editor.font_size;
        let wrap = editor.word_wrap;
        let color = TEXT.get();
        if doc
            .derived
            .as_ref()
            .is_none_or(|d| d.color != color || d.text != doc.text)
        {
            let colors = doc
                .highlighter
                .as_mut()
                .and_then(|h| h.spans(&doc.text))
                .map(|spans| spans.copied().collect::<Vec<_>>());
            doc.touched = std::time::Instant::now();
            doc.derived = Some(Derived {
                text: doc.text.clone(),
                color,
                lines: doc.text.bytes().filter(|&b| b == b'\n').count() + 1,
                longest: doc.text.lines().map(str::len).max().unwrap_or(0) as f32,
                unit: indent_unit(&doc.text),
                colors,
                conflicts: conflicts::find(&doc.text),
            });
        }
        let (lines, longest) = doc
            .derived
            .as_ref()
            .map_or((1, 0.0), |d| (d.lines, d.longest));
        if lines != doc.numbered_lines {
            doc.numbers = (1..=lines)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            doc.numbered_lines = lines;
        }
        // Guardado automático tras una pausa al escribir.
        if !read_only && doc.dirty && editor.auto_save == prefs::AutoSave::AfterDelay {
            let pause = std::time::Duration::from_secs(1);
            match pause.checked_sub(doc.touched.elapsed()) {
                Some(left) => ui.ctx().request_repaint_after(left),
                None => doc.save(),
            }
        }
        let font = FontId::new(size, theme::editor_family(ui.ctx()));
        let viewport_rows = (ui.available_height() / (size * 1.2)).ceil() as usize;
        let salt = doc.path.clone();

        let area = ui.available_rect_before_wrap();
        let map_width = if area.width() >= MAP_MIN_EDITOR {
            MAP_WIDTH
        } else {
            0.0
        };
        let (text_area, map_area) = area.split_left_right_at_x(area.right() - map_width);

        // Con ajuste de línea no hay desplazamiento horizontal: el texto se parte al ancho.
        let mut scroll = ScrollArea::new([!wrap, true])
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .id_salt(("file-editor", &salt));
        if let Some(y) = doc.scroll_to.take() {
            scroll = scroll.vertical_scroll_offset(y);
        }
        let json = matches!(language(&doc.path), "JSON");
        let code_area = text_area.with_max_x(text_area.right() - RIGHT_GAP);
        let mut text_ui = ui.new_child(egui::UiBuilder::new().max_rect(code_area));
        let mut row_height = size * 1.2;
        let output = scroll.show(&mut text_ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if editor.line_numbers {
                    // Con ajuste de línea, una fila partida deja su número en blanco.
                    let numbers = match &doc.layout {
                        Some(l) if wrap && l.wrap.is_finite() => &l.numbers,
                        _ => &doc.numbers,
                    };
                    // Tan ancha como el número más largo: sin hueco vacío a la izquierda.
                    let digits = lines.to_string().len().max(2) as f32;
                    let gutter = digits * size * 0.62 + GUTTER_PAD;
                    ui.allocate_ui_with_layout(
                        vec2(gutter, 0.0),
                        Layout::top_down(Align::Max),
                        |ui| {
                            ui.set_width(gutter);
                            ui.label(line_numbers(numbers, &doc.marks, font.clone()));
                        },
                    );
                    ui.add_space(GUTTER_GAP);
                } else {
                    ui.add_space(12.0);
                }
                let width = if wrap {
                    ui.available_width()
                } else {
                    ui.available_width().max(longest * size * 0.63 + 48.0)
                };
                let highlighter = &mut doc.highlighter;
                let cache = &mut doc.layout;
                // Cada número de la columna queda en la fila donde empieza su línea.
                let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
                    let text = text.as_str();
                    let scale = ui.ctx().pixels_per_point();
                    let color = TEXT.get();
                    let wrap_at = if wrap {
                        wrap_width.max(40.0).floor()
                    } else {
                        f32::INFINITY
                    };
                    if let Some(last) = cache.as_ref().filter(|l| {
                        l.scale == scale
                            && l.color == color
                            && l.font == font
                            && l.wrap == wrap_at
                            && l.text == text
                    }) {
                        return last.galley.clone();
                    }
                    let mut job = code::job(highlighter.as_mut(), text, font.clone());
                    job.wrap.max_width = wrap_at;
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let (numbers, tops) = row_numbers(&galley);
                    *cache = Some(TextLayout {
                        text: text.to_owned(),
                        scale,
                        color,
                        font: font.clone(),
                        wrap: wrap_at,
                        galley: galley.clone(),
                        numbers,
                        tops,
                    });
                    galley
                };
                let id = ui.make_persistent_id(("file-text", &salt));
                let at = (doc.selection.0 == doc.selection.1)
                    .then(|| byte_at(&doc.text, doc.selection.0));
                if read_only {
                    doc.complete.close();
                } else if at.is_some_and(|at| {
                    // La sugerencia va antes: con ella a la vista, Tab es suyo.
                    ghost.before(ui, id, &doc.path, &mut doc.text, at)
                }) {
                    doc.complete.close();
                    doc.dirty = true;
                    doc.error = None;
                } else if doc.complete.before(ui, id, &mut doc.text)
                    // Después de la lista: abierta, Enter acepta la opción.
                    || line_keys(ui, id, &doc.path, &mut doc.text)
                    || auto_indent(ui, id, &doc.path, &mut doc.text)
                    || bracket_pairs(ui, id, &mut doc.text)
                {
                    doc.dirty = true;
                    doc.error = None;
                }
                let mut filter = doc.complete.filter();
                // Con una sugerencia a la vista, Escape la descarta sin soltar el texto.
                filter.escape |= at.is_some_and(|at| ghost.fits(&doc.path, &doc.text, at));
                // Una cadena prestada se puede seleccionar, pero no escribir.
                let mut locked = if read_only { doc.text.as_str() } else { "" };
                let buffer: &mut dyn egui::TextBuffer = if read_only {
                    &mut locked
                } else {
                    &mut doc.text
                };
                let edit = TextEdit::multiline(buffer)
                    .layouter(&mut layouter)
                    .id(id)
                    .font(font.clone())
                    .text_color(TEXT.get())
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .event_filter(filter)
                    .desired_width(width)
                    .desired_rows(viewport_rows.max(lines));
                let output = edit.show(ui);
                let response = &output.response;
                if response.has_focus()
                    && let Some(range) = output.cursor_range
                {
                    // Re Pág / Av Pág: egui no las trae. Mueven el cursor una pantalla y la vista con él.
                    let (down, up, shift) = ui.input_mut(|i| {
                        let shift = i.modifiers.shift;
                        let down = i.consume_key(Modifiers::SHIFT, Key::PageDown)
                            || i.consume_key(Modifiers::NONE, Key::PageDown);
                        let up = i.consume_key(Modifiers::SHIFT, Key::PageUp)
                            || i.consume_key(Modifiers::NONE, Key::PageUp);
                        (down, up, shift)
                    });
                    if down || up {
                        let page = (text_area.height() - row_height).max(row_height);
                        let from = output.galley.pos_from_cursor(range.primary);
                        let sign = if down { 1.0 } else { -1.0 };
                        let target = vec2(from.center().x, from.center().y + sign * page);
                        let to = output.galley.cursor_from_pos(target);
                        let moved = output.galley.pos_from_cursor(to).center().y - from.center().y;
                        let range = if shift {
                            CCursorRange::two(range.secondary, to)
                        } else {
                            CCursorRange::one(to)
                        };
                        let mut state = output.state.clone();
                        state.cursor.set_char_range(Some(range));
                        state.store(ui.ctx(), response.id);
                        // La vista se mueve a la vez que el cursor: sin animación que lo persiga.
                        *doc.page.get_or_insert(0.0) += moved;
                        ui.ctx().request_repaint();
                    }
                }
                response.context_menu(|ui| {
                    if menu::item(ui, t("ed.sendSelection"), Some("Ctrl+L"), true).clicked() {
                        *send = true;
                    }
                });
                if let Some(range) = output.cursor_range {
                    let [a, b] = range.sorted_cursors();
                    let (from, to) = doc.selection;
                    // El botón derecho (o la tecla de menú) sobre lo seleccionado no lo deshace.
                    let keep = from < to
                        && range.is_empty()
                        && (from..=to).contains(&a.index.0)
                        && response.hovered()
                        && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary));
                    if keep {
                        let cursor = |at| CCursor::new(CharIndex(at));
                        let mut state = output.state.clone();
                        state
                            .cursor
                            .set_char_range(Some(CCursorRange::two(cursor(from), cursor(to))));
                        state.store(ui.ctx(), response.id);
                        ui.ctx().request_repaint();
                    } else {
                        doc.selection = (a.index.0, b.index.0);
                    }
                }
                // Se pinta aparte para poder tocar el texto, que el campo tiene prestado.
                let cursor = output
                    .cursor_range
                    .filter(|r| r.is_empty())
                    .map(|r| r.primary);
                let below = cursor.map_or(output.galley_pos, |c| {
                    output.galley_pos + output.galley.pos_from_cursor(c).left_bottom().to_vec2()
                });
                let focused = response.has_focus();
                if response.changed() {
                    doc.dirty = true;
                    doc.error = None;
                }
                let at = cursor.map(|c| byte_at(&doc.text, c.index.0));
                doc.caret = at.filter(|_| focused && !read_only);
                // La lista de palabras pedida con Ctrl+Espacio manda sobre la sugerencia.
                let suggested = !doc.complete.explicit()
                    && doc
                        .caret
                        .is_some_and(|at| ghost.fits(&doc.path, &doc.text, at));
                if suggested {
                    doc.complete.close();
                } else if !read_only {
                    let popup = &mut doc.complete;
                    if popup.after(ui, id, &mut doc.text, at, json, below, focused) {
                        doc.dirty = true;
                        doc.error = None;
                        ui.ctx().request_repaint();
                    }
                }
                if let Some(find) = find {
                    highlight_matches(ui, find, &doc.text, &output.galley, output.galley_pos);
                }
                if let Some(jump) = doc.jump.take() {
                    let cursor = |at| CCursor::new(CharIndex(at));
                    let mut state = output.state.clone();
                    state.cursor.set_char_range(Some(CCursorRange::two(
                        cursor(jump.from),
                        cursor(jump.to),
                    )));
                    state.store(ui.ctx(), response.id);
                    if jump.focus {
                        response.request_focus();
                    }
                    doc.selection = (jump.from, jump.to);
                    let at = output.galley.pos_from_cursor(cursor(jump.from));
                    ui.scroll_to_rect(
                        at.translate(output.galley_pos.to_vec2()),
                        Some(Align::Center),
                    );
                    ui.ctx().request_repaint();
                }
                row_height = output
                    .galley
                    .rows
                    .first()
                    .map_or(size * 1.2, |row| row.rect().height());
                doc.row_height = row_height;
                if editor.auto_save == prefs::AutoSave::OnFocusChange && !read_only {
                    let window = ui.input(|i| i.viewport().focused.unwrap_or(true));
                    if doc.dirty && ((doc.had_focus && !focused) || !window) {
                        doc.save();
                    }
                }
                doc.had_focus = focused;
                decorate(
                    ui,
                    doc,
                    response.rect,
                    row_height,
                    &output.galley,
                    output.galley_pos,
                    output.cursor_range.map(|c| c.primary),
                );
                if suggested && let Some(cursor) = cursor {
                    let caret = output
                        .galley
                        .pos_from_cursor(cursor)
                        .translate(output.galley_pos.to_vec2());
                    ghost.paint(ui, caret, output.galley_pos.x, &font);
                }
            });
        });

        if let Some(moved) = doc.page.take() {
            let offset = output.state.clamped_offset().y;
            // Sin pasarse del final: pedir más de lo que hay hace que la vista rebote al recortarse.
            let last = (output.content_size.y - output.inner_rect.height()).max(0.0);
            doc.scroll_to = Some((offset + moved).clamp(0.0, last));
            ui.ctx().request_repaint();
        }

        if let Some(open) = find {
            let (a, b) = doc.selection;
            let selected = (byte_at(&doc.text, a), byte_at(&doc.text, b));
            match open.show(ui, text_area, &doc.text, selected) {
                Some(Step::Go(from, to)) => {
                    doc.jump = Some(Jump {
                        from: char_at(&doc.text, from),
                        to: char_at(&doc.text, to),
                        focus: false,
                    });
                    ui.ctx().request_repaint();
                }
                Some(Step::Replaced(text, at)) => {
                    let mut at = at.min(text.len());
                    while !text.is_char_boundary(at) {
                        at -= 1;
                    }
                    let at = char_at(&text, at);
                    doc.text = text;
                    doc.dirty = true;
                    doc.error = None;
                    doc.selection = (at, at);
                    doc.jump = Some(Jump {
                        from: at,
                        to: at,
                        focus: false,
                    });
                    ui.ctx().request_repaint();
                }
                Some(Step::Close) => *find = None,
                None => {}
            }
        }

        if map_width > 0.0 {
            let top = (output.state.clamped_offset().y - 4.0).max(0.0) / row_height;
            let visible = output.inner_rect.height() / row_height;
            let colors = doc.derived.as_ref().and_then(|d| d.colors.as_deref());
            if let Some(line) = minimap(ui, map_area, &doc.text, colors, lines, top, visible) {
                doc.scroll_to = Some(line * row_height);
                ui.ctx().request_repaint();
            }
        }
    }
}

/// Fondo sobre cada coincidencia de lo que se está buscando.
fn highlight_matches(
    ui: &Ui,
    find: &Find,
    text: &str,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
) {
    let clip = ui.clip_rect();
    // Los bytes se traducen a caracteres avanzando una sola vez por el texto.
    let (mut byte, mut index) = (0, 0);
    let mut advance = |to: usize| {
        index += text[byte..to].chars().count();
        byte = to;
        CCursor::new(CharIndex(index))
    };
    for (from, to) in find.matches(text).unwrap_or_default() {
        let start = galley.pos_from_cursor(advance(from));
        let end = galley.pos_from_cursor(advance(to));
        let area = Rect::from_min_max(start.min, end.max).translate(galley_pos.to_vec2());
        if area.bottom() >= clip.top() && area.top() <= clip.bottom() {
            ui.painter()
                .rect_filled(area, 2.0, WARNING.get().gamma_multiply(0.25));
        }
    }
}

/// Vista en miniatura del archivo, con un recuadro sobre la parte visible. `top` y `visible` son
/// la primera línea que se ve y cuántas caben. Devuelve la línea a la que se pide ir.
fn minimap(
    ui: &mut Ui,
    rect: Rect,
    text: &str,
    colors: Option<&[Span]>,
    lines: usize,
    top: f32,
    visible: f32,
) -> Option<f32> {
    let response = ui.interact(rect, ui.scope_id().with("minimap"), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.vline(
        rect.left() + 0.5,
        rect.y_range(),
        Stroke::new(1.0, LINE.get()),
    );

    let max_top = (lines as f32 - visible).max(0.0);
    let full = lines as f32 * MAP_LINE;
    // Si la miniatura no cabe, se desplaza en proporción a lo avanzado en el archivo.
    let progress = if max_top > 0.0 {
        (top / max_top).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let shift = (full - rect.height()).max(0.0) * progress;

    let first = (shift / MAP_LINE) as usize;
    let count = (rect.height() / MAP_LINE) as usize + 2;
    let max_cols = ((rect.width() - 8.0) / MAP_CHAR) as usize;
    let color = MUTED.get().gamma_multiply(0.7);
    // Tramo de color en curso y byte en el que termina.
    let mut spans = colors.unwrap_or_default().iter();
    let (mut span_end, mut span_color) = (0, color);
    let mut line_start = 0;
    for (i, line) in text.split('\n').enumerate().take(first + count) {
        let offset = line_start;
        line_start += line.len() + 1;
        if i < first {
            continue;
        }
        let y = rect.top() + i as f32 * MAP_LINE - shift;
        // Cada tramo sin espacios y de un mismo color es un bloque; el tabulador ocupa 4 columnas.
        let mut col = 0;
        let mut block: Option<(usize, egui::Color32)> = None;
        let chars = line
            .char_indices()
            .chain(std::iter::once((line.len(), ' ')));
        for (at, c) in chars {
            while offset + at >= span_end {
                let Some(span) = spans.next() else {
                    span_end = usize::MAX;
                    span_color = color;
                    break;
                };
                span_end += span.len;
                let [r, g, b] = span.color;
                span_color = egui::Color32::from_rgb(r, g, b).gamma_multiply(0.75);
            }
            let blank = c.is_whitespace() || col >= max_cols;
            if let Some((from, fill)) = block
                && (blank || fill != span_color)
            {
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(rect.left() + 6.0 + from as f32 * MAP_CHAR, y),
                        pos2(
                            rect.left() + 6.0 + col as f32 * MAP_CHAR,
                            y + MAP_LINE - 1.0,
                        ),
                    ),
                    0.0,
                    fill,
                );
                block = None;
            }
            if col >= max_cols {
                break;
            }
            if !blank && block.is_none() {
                block = Some((col, span_color));
            }
            col += if c == '\t' { 4 } else { 1 };
        }
    }

    let slider = Rect::from_min_size(
        pos2(rect.left() + 1.0, rect.top() + top * MAP_LINE - shift),
        vec2(rect.width() - 1.0, visible.min(lines as f32) * MAP_LINE),
    );
    let active = response.hovered() || response.dragged();
    painter.rect_filled(
        slider,
        0.0,
        ACCENT
            .get()
            .gamma_multiply(if active { 0.28 } else { 0.18 }),
    );
    // Franja en el borde izquierdo para localizarlo de un vistazo.
    painter.rect_filled(
        Rect::from_min_size(slider.min, vec2(2.0, slider.height())),
        0.0,
        ACCENT.get(),
    );

    let pointer = response.interact_pointer_pos()?;
    let target = if response.dragged() {
        // El recuadro sigue al ratón a lo largo de todo su recorrido.
        let travel = full.min(rect.height()) - slider.height();
        (pointer.y - rect.top() - slider.height() / 2.0) / travel.max(1.0) * max_top
    } else if response.clicked() {
        (pointer.y - rect.top() + shift) / MAP_LINE - visible / 2.0
    } else {
        return None;
    };
    Some(target.clamp(0.0, max_top))
}

/// Un nivel de sangría del archivo: tabulador o los espacios que use.
fn indent_string(text: &str) -> String {
    if text.lines().any(|l| l.starts_with('\t')) {
        "\t".to_owned()
    } else {
        " ".repeat(indent_unit(text))
    }
}

/// Aplica un cambio de `lines` al texto y deja la selección donde dice.
fn apply_edit(
    ui: &Ui,
    id: egui::Id,
    mut state: egui::text_edit::TextEditState,
    text: &mut String,
    edit: Edit,
) {
    text.replace_range(edit.range, &edit.insert);
    let at = |byte: usize| CCursor::new(CharIndex(text[..byte].chars().count()));
    let range = CCursorRange::two(at(edit.select.start), at(edit.select.end));
    state.cursor.set_char_range(Some(range));
    state.store(ui.ctx(), id);
}

enum LineKey {
    Indent(bool),
    Move(bool),
    Copy(bool),
    Delete,
    Open(bool),
    Comment,
}

/// Teclas por líneas, como en la app anterior: Tab y Mayús+Tab sangran; Alt+↑/↓ mueve y
/// Mayús+Alt+↑/↓ copia; Ctrl+Mayús+K borra; Ctrl+Intro (con Mayús, encima) abre línea; Ctrl+/
/// comenta; Ctrl+] y Ctrl+[ sangran. Devuelve si cambió el texto.
fn line_keys(ui: &Ui, id: egui::Id, path: &Path, text: &mut String) -> bool {
    if !ui.memory(|m| m.has_focus(id)) {
        return false;
    }
    let ctrl = Modifiers::COMMAND;
    let key = ui.input_mut(|i| {
        let mut hit = |modifiers, key| i.consume_key(modifiers, key);
        Some(
            if hit(Modifiers::SHIFT, Key::Tab) || hit(ctrl, Key::OpenBracket) {
                LineKey::Indent(false)
            } else if hit(Modifiers::NONE, Key::Tab) || hit(ctrl, Key::CloseBracket) {
                LineKey::Indent(true)
            } else if hit(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowUp) {
                LineKey::Copy(true)
            } else if hit(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowDown) {
                LineKey::Copy(false)
            } else if hit(Modifiers::ALT, Key::ArrowUp) {
                LineKey::Move(true)
            } else if hit(Modifiers::ALT, Key::ArrowDown) {
                LineKey::Move(false)
            } else if hit(ctrl | Modifiers::SHIFT, Key::K) {
                LineKey::Delete
            } else if hit(ctrl | Modifiers::SHIFT, Key::Enter) {
                LineKey::Open(false)
            } else if hit(ctrl, Key::Enter) {
                LineKey::Open(true)
            } else if hit(ctrl, Key::Slash) {
                LineKey::Comment
            } else {
                return None;
            },
        )
    });
    let Some(key) = key else {
        return false;
    };
    let Some(state) = TextEdit::load_state(ui.ctx(), id) else {
        return false;
    };
    let Some(range) = state.cursor.char_range() else {
        return false;
    };
    let [a, b] = range.sorted_cursors();
    let sel = byte_at(text, a.index.0)..byte_at(text, b.index.0);
    let edit = match key {
        LineKey::Indent(more) => lines::indent(text, &sel, &indent_string(text), more),
        LineKey::Move(up) => lines::move_lines(text, &sel, up),
        LineKey::Copy(up) => lines::copy_lines(text, &sel, up),
        LineKey::Delete => lines::delete_lines(text, &sel),
        LineKey::Open(below) => Some(lines::open_line(text, &sel, below)),
        LineKey::Comment => path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(lines::comment_prefix)
            .and_then(|prefix| lines::toggle_comment(text, &sel, prefix)),
    };
    let Some(edit) = edit else {
        return false;
    };
    apply_edit(ui, id, state, text, edit);
    true
}

/// Cierra paréntesis, corchetes, llaves y comillas al teclearlos, salta el cierre que ya está,
/// envuelve la selección y, con Retroceso entre un par vacío, borra los dos.
fn bracket_pairs(ui: &Ui, id: egui::Id, text: &mut String) -> bool {
    if !ui.memory(|m| m.has_focus(id)) {
        return false;
    }
    let typed = ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Text(t) if t.chars().count() == 1 => t.chars().next(),
            _ => None,
        })
    });
    let backspace =
        typed.is_none() && ui.input(|i| i.key_pressed(Key::Backspace) && i.modifiers.is_none());
    if typed.is_none() && !backspace {
        return false;
    }
    let Some(state) = TextEdit::load_state(ui.ctx(), id) else {
        return false;
    };
    let Some(range) = state.cursor.char_range() else {
        return false;
    };
    let [a, b] = range.sorted_cursors();
    let sel = byte_at(text, a.index.0)..byte_at(text, b.index.0);
    let edit = match typed {
        Some(c) => lines::type_pair(text, &sel, c),
        None => lines::backspace_pair(text, &sel),
    };
    let Some(edit) = edit else {
        return false;
    };
    // Solo si de verdad se hace el cambio se le quita la tecla al campo.
    ui.input_mut(|i| match typed {
        Some(_) => {
            if let Some(at) = i
                .events
                .iter()
                .position(|e| matches!(e, egui::Event::Text(t) if t.chars().count() == 1))
            {
                i.events.remove(at);
            }
        }
        None => {
            i.consume_key(Modifiers::NONE, Key::Backspace);
        }
    });
    apply_edit(ui, id, state, text, edit);
    true
}

/// Enter con la sangría de la línea. Devuelve si cambió el texto; sin sangría que poner, la tecla
/// se deja para el campo.
fn auto_indent(ui: &Ui, id: egui::Id, path: &Path, text: &mut String) -> bool {
    if !ui.memory(|m| m.has_focus(id)) || !ui.input(|i| i.key_pressed(Key::Enter)) {
        return false;
    }
    let Some(mut state) = TextEdit::load_state(ui.ctx(), id) else {
        return false;
    };
    let Some(range) = state.cursor.char_range() else {
        return false;
    };
    let [a, b] = range.sorted_cursors();
    let unit = indent_string(text);
    let colon = matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("py" | "yaml" | "yml")
    );
    let selection = byte_at(text, a.index.0)..byte_at(text, b.index.0);
    let change = indent::newline(text, selection, &unit, colon);
    if change.insert == "\n" || !ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        return false;
    }
    text.replace_range(change.range, &change.insert);
    let cursor = CCursor::new(CharIndex(text[..change.cursor].chars().count()));
    state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
    state.store(ui.ctx(), id);
    true
}

/// Espacios que ocupa un nivel: la menor sangría del archivo (una de 1 suele ser un comentario).
fn indent_unit(text: &str) -> usize {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .filter(|&n| n > 1)
        .min()
        .unwrap_or(4)
}

/// Los caracteres (desde, hasta) de cada nivel de sangría de una línea. Un tabulador es un nivel.
fn indent_levels(line: impl Iterator<Item = char>, unit: usize) -> Vec<(usize, usize)> {
    let mut levels = Vec::new();
    let (mut from, mut at) = (0, 0);
    for c in line {
        if c != ' ' && c != '\t' {
            break;
        }
        at += 1;
        if c == '\t' || at - from == unit {
            levels.push((from, at));
            from = at;
        }
    }
    if at > from {
        levels.push((from, at));
    }
    levels
}

/// Traza una guía al inicio de cada nivel de sangría de las líneas a la vista, un color por nivel.
fn indent_rainbow(
    painter: &egui::Painter,
    unit: usize,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    clip: Rect,
) {
    for row in &galley.rows {
        let area = row.rect().translate(galley_pos.to_vec2());
        if area.bottom() < clip.top() {
            continue;
        }
        if area.top() > clip.bottom() {
            break;
        }
        let left = galley_pos.x + row.pos.x;
        let levels = indent_levels(row.glyphs.iter().map(|g| g.chr), unit);
        for (level, (from, _)) in levels.into_iter().enumerate() {
            let (r, g, b) = RAINBOW[level % RAINBOW.len()];
            let color = egui::Color32::from_rgb(r, g, b).gamma_multiply(RAINBOW_ALPHA);
            painter.vline(
                left + row.glyphs[from].pos.x + 0.5,
                area.y_range(),
                Stroke::new(1.0, color),
            );
        }
    }
}

/// El signo junto al cursor y su pareja, con fondo.
fn bracket_pair(
    painter: &egui::Painter,
    text: &str,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    cursor: egui::text::CCursor,
) {
    let at = byte_at(text, cursor.index.0);
    let Some((a, b)) = lines::matching_bracket(text, at) else {
        return;
    };
    for byte in [a, b] {
        let from = char_at(text, byte);
        let start = galley.pos_from_cursor(CCursor::new(CharIndex(from)));
        let end = galley.pos_from_cursor(CCursor::new(CharIndex(from + 1)));
        let area = Rect::from_min_max(
            start.left_top(),
            pos2(end.left().max(start.left() + 1.0), start.bottom()),
        )
        .translate(galley_pos.to_vec2());
        painter.rect_filled(area, 2.0, ACCENT.get().gamma_multiply(0.25));
    }
}

/// Marcas de git junto a los números, quién cambió la línea del cursor y el fondo de los conflictos.
fn decorate(
    ui: &Ui,
    doc: &Doc,
    rect: Rect,
    row_height: f32,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    cursor: Option<egui::text::CCursor>,
) {
    let painter = ui.painter();
    // La altura de cada línea sale del texto maquetado: con ajuste de línea no es línea × fila.
    let tops = doc.layout.as_ref().map_or(&[][..], |l| &l.tops);
    let end = galley_pos.y + galley.size().y;
    let top = |line: usize| tops.get(line).map_or(end, |y| galley_pos.y + y);
    let clip = ui.clip_rect();
    let visible = |y: f32| y + row_height >= clip.top() && y <= clip.bottom();
    let derived = doc.derived.as_ref();
    indent_rainbow(
        painter,
        derived.map_or(4, |d| d.unit),
        galley,
        galley_pos,
        clip,
    );
    if let Some(cursor) = cursor {
        bracket_pair(painter, &doc.text, galley, galley_pos, cursor);
    }
    // La línea del cursor, recuadrada de lado a lado.
    if let Some(cursor) = cursor
        && let Some(row) = galley.rows.get(galley.layout_from_cursor(cursor).row)
    {
        let area = Rect::from_x_y_ranges(
            rect.left()..=clip.right(),
            row.rect().translate(galley_pos.to_vec2()).y_range(),
        );
        painter.rect(
            area,
            0.0,
            ACCENT.get().gamma_multiply(0.07),
            Stroke::new(1.0, ACCENT.get().gamma_multiply(0.3)),
            StrokeKind::Inside,
        );
    }
    for c in derived.map_or(&[][..], |d| &d.conflicts) {
        for (from, to, color) in [
            (c.start, c.middle, OK.get()),
            (c.middle, c.end + 1, ACCENT.get()),
        ] {
            let area =
                Rect::from_min_max(pos2(rect.left(), top(from)), pos2(clip.right(), top(to)));
            painter.rect_filled(area, 0.0, color.gamma_multiply(0.12));
        }
    }
    let Some(info) = &doc.git else {
        return;
    };
    // Con cambios sin guardar las líneas ya no casan con lo que git vio.
    if doc.dirty {
        return;
    }
    for (&line, mark) in &info.marks {
        let y = top(line.saturating_sub(1));
        if !visible(y) {
            continue;
        }
        let (color, height) = match mark {
            Mark::Added => (GIT_ADDED.get(), row_height),
            Mark::Modified => (GIT_STAGED.get(), row_height),
            Mark::Deleted => (DANGER.get(), 4.0),
        };
        let bar = Rect::from_min_size(pos2(rect.left() - 8.0, y), vec2(3.0, height));
        painter.rect_filled(bar, 0.0, color);
    }
    let (Some(blame), Some(cursor)) = (&info.blame, cursor) else {
        return;
    };
    let line = galley.layout_from_cursor(cursor).row;
    let (Some(author), Some(row)) = (blame.line(line), galley.rows.get(line)) else {
        return;
    };
    let text = if author.uncommitted {
        t("ed.blameUncommitted").to_owned()
    } else {
        let name = if author.mine {
            t("ed.blameYou")
        } else {
            &author.name
        };
        tv(
            "ed.blameLine",
            &[
                ("name", name),
                ("when", &ago(author.time)),
                ("summary", &author.summary),
            ],
        )
    };
    painter.text(
        galley_pos + vec2(row.rect().right() + 36.0, row.rect().center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(11.5),
        MUTED.get().gamma_multiply(0.7),
    );
}

/// Con conflictos de fusión en el archivo: botones para quedarse con una versión del que se ve.
fn conflict_bar(ui: &mut Ui, doc: &mut Doc) {
    let found = conflicts::find(&doc.text);
    if found.is_empty() {
        return;
    }
    doc.conflict = doc.conflict.min(found.len() - 1);
    let current = &found[doc.conflict];
    let mut choice = None;
    let mut jump = None;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(8.0);
        let small = |t: &str, c| RichText::new(t).size(11.0).color(c);
        ui.label(small(
            &tv(
                "ed.conflictCount",
                &[
                    ("n", &(doc.conflict + 1).to_string()),
                    ("total", &found.len().to_string()),
                ],
            ),
            DANGER.get(),
        ));
        if ui.button(small("‹", MUTED.get())).clicked() {
            jump = Some((doc.conflict + found.len() - 1) % found.len());
        }
        if ui.button(small("›", MUTED.get())).clicked() {
            jump = Some((doc.conflict + 1) % found.len());
        }
        let ours = ui
            .button(small(t("ed.keepCurrent"), OK.get()))
            .on_hover_text(&current.current_label);
        if ours.clicked() {
            choice = Some(Choice::Current);
        }
        let theirs = ui
            .button(small(t("ed.keepIncoming"), ACCENT.get()))
            .on_hover_text(&current.incoming_label);
        if theirs.clicked() {
            choice = Some(Choice::Incoming);
        }
        if ui.button(small(t("ed.keepBoth"), MUTED.get())).clicked() {
            choice = Some(Choice::Both);
        }
    });
    if let Some(i) = jump {
        doc.conflict = i;
        doc.scroll_to = Some(found[i].start.saturating_sub(2) as f32 * doc.row_height);
    }
    // Como en la app anterior, se guarda tras cada elección.
    if let Some(choice) = choice {
        doc.text = conflicts::resolve(&doc.text, current, choice);
        doc.dirty = true;
        doc.save();
    }
}

/// Por cada fila del texto ya maquetado: el número de su línea (en blanco si es la continuación de
/// una fila partida) y la altura a la que empieza cada línea.
fn row_numbers(galley: &egui::Galley) -> (String, Vec<f32>) {
    let mut numbers = String::new();
    let mut tops = Vec::new();
    let mut starts = true;
    for (i, row) in galley.rows.iter().enumerate() {
        if i > 0 {
            numbers.push('\n');
        }
        if starts {
            tops.push(row.rect().top());
            numbers.push_str(&tops.len().to_string());
        }
        starts = row.ends_with_newline;
    }
    (numbers, tops)
}

/// La columna de números, con las líneas con problemas resaltadas.
fn line_numbers(numbers: &str, marks: &[(usize, bool)], font: FontId) -> LayoutJob {
    let normal = TextFormat::simple(font.clone(), MUTED.get().gamma_multiply(0.6));
    let mut job = LayoutJob {
        halign: Align::RIGHT,
        ..Default::default()
    };
    if marks.is_empty() {
        job.append(numbers, 0.0, normal);
        return job;
    }
    for number in numbers.split_inclusive('\n') {
        // Si en la línea hay un error y un aviso, manda el error. Las filas en blanco no tienen número.
        let line = number.trim().parse::<usize>().ok();
        let mark = marks
            .iter()
            .filter(|(l, _)| Some(*l) == line)
            .map(|m| m.1)
            .min();
        let format = match mark {
            Some(warning) => {
                let color = if warning { WARNING.get() } else { DANGER.get() };
                let mut format = TextFormat::simple(font.clone(), color);
                format.background = color.gamma_multiply(0.18);
                format
            }
            None => normal.clone(),
        };
        job.append(number, 0.0, format);
    }
    job
}

fn is_markdown(path: &Path) -> bool {
    language(path) == "Markdown"
}

/// Los dos botones de un Markdown, de derecha a izquierda: código/vista previa y lado a lado.
fn view_buttons(ui: &mut Ui, right: egui::Pos2, view: &mut View) {
    let mut x = right.x;
    let preview = *view == View::Preview;
    let buttons = [
        (
            if preview {
                t("ed.showCode")
            } else {
                t("ed.showRendered")
            },
            false,
            if preview { View::Source } else { View::Preview },
        ),
        (
            t("ed.previewSide"),
            *view == View::Side,
            if *view == View::Side {
                View::Source
            } else {
                View::Side
            },
        ),
    ];
    for (i, (tip, active, next)) in buttons.into_iter().enumerate() {
        let r = Rect::from_center_size(pos2(x - 10.0, right.y), vec2(20.0, 18.0));
        x -= 24.0;
        let response = ui.interact(r, Id::unique(("md-view", i)), Sense::click());
        if active || response.hovered() {
            ui.painter().rect_filled(r, 5.0, ACCENT_BG.get());
        }
        let color = if active || response.hovered() {
            ACCENT.get()
        } else {
            MUTED.get()
        };
        let stroke = Stroke::new(1.2, color);
        let p = ui.painter();
        let c = r.center();
        if i == 1 {
            // Dos columnas.
            let frame = Rect::from_center_size(c, vec2(12.0, 10.0));
            p.rect_stroke(frame, 1.0, stroke, StrokeKind::Inside);
            p.vline(c.x, frame.y_range(), stroke);
        } else if preview {
            // «</>»: volver al código.
            p.line_segment([c + vec2(1.3, -4.5), c + vec2(-1.3, 4.5)], stroke);
            for side in [-1.0, 1.0] {
                let tip = c + vec2(side * 7.0, 0.0);
                p.line_segment([tip, tip + vec2(-side * 3.5, -3.5)], stroke);
                p.line_segment([tip, tip + vec2(-side * 3.5, 3.5)], stroke);
            }
        } else {
            // Un ojo.
            p.circle_stroke(c, 2.0, stroke);
            for up in [-1.0, 1.0] {
                p.add(egui::Shape::line(
                    vec![
                        c + vec2(-6.5, 0.0),
                        c + vec2(-3.0, up * 3.5),
                        c + vec2(3.0, up * 3.5),
                        c + vec2(6.5, 0.0),
                    ],
                    stroke,
                ));
            }
        }
        if response.on_hover_text(tip).clicked() {
            *view = next;
        }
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
        _ => t("ed.plainText"),
    }
}

#[cfg(test)]
#[path = "../../../../tests/widgets/editor/file_editor/mod.rs"]
mod tests;
