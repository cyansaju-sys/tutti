//! Explorador del proyecto, como el de la app anterior: árbol con carpetas compactas, menú de clic
//! derecho, nombres que se escriben en el propio árbol, portapapeles de archivos, arrastrar para
//! mover, selección múltiple y teclado.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Image, Key, Modifiers, Pos2, Rect, Response, ScrollArea,
    Sense, SetOpenCommand, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};

use crate::functions::{files, storage};
use crate::i18n::{t, tv};
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::glyphs::{
    chevron, icon_collapse, icon_new_file, icon_new_folder, icon_open_folder, icon_refresh,
};
use crate::ui::icons;
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT, overlay};
use crate::widgets::menu;

/// Los iconos de los menús: los de Material que usaba la app anterior.
macro_rules! icon {
    ($name:literal) => {
        egui::include_image!(concat!("../../../assets/menu/", $name, ".svg"))
    };
}

const ROW_HEIGHT: f32 = 24.0;
const INDENT: f32 = 12.0;
/// Tamaño de los iconos de archivo y carpeta: el del texto del título.
const ICON: f32 = 14.0;
const HEADER_HEIGHT: f32 = 22.0;
const BUTTON: f32 = 26.0;
/// Cada cuánto se vuelve a leer el disco.
const REFRESH: f64 = 5.0;
const COLLAPSED_KEY: &str = "tutti.files.rootCollapsed";

#[derive(Clone)]
struct Entry {
    path: PathBuf,
    name: String,
    is_dir: bool,
}

/// Lo que el árbol le pide a la aplicación.
pub enum TreeEvent {
    OpenFile(PathBuf),
    OpenFolder,
    /// Un archivo o carpeta cambió de ruta: las pestañas lo siguen.
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
    Removed(PathBuf),
    /// Algo cambió en el disco desde aquí.
    Changed,
    Error(String),
}

/// Botones de la cabecera del explorador.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    OpenFolder,
    Collapse,
    Refresh,
    NewFolder,
    NewFile,
}

impl Action {
    /// Todos los botones (explorador de archivos).
    pub const ALL: &'static [Action] = &[
        Action::OpenFolder,
        Action::Collapse,
        Action::Refresh,
        Action::NewFolder,
        Action::NewFile,
    ];
}

/// Qué se está nombrando en el árbol.
enum Naming {
    New { dir: PathBuf, is_dir: bool },
    Rename { path: PathBuf, is_dir: bool },
}

struct NameField {
    what: Naming,
    name: String,
    /// Todavía no ha tomado el foco.
    fresh: bool,
}

/// Una fila: las carpetas compactadas («a / b») o un solo elemento (la última es la que cuenta).
struct Row {
    chain: Vec<Entry>,
    depth: usize,
}

impl Row {
    fn entry(&self) -> &Entry {
        &self.chain[self.chain.len() - 1]
    }
}

/// Lo que se pide desde un menú o con el teclado.
enum Command {
    New(PathBuf, bool),
    Cut(Vec<PathBuf>),
    Copy(Vec<PathBuf>),
    Paste(PathBuf),
    CopyText(String),
    Rename(PathBuf, bool),
    Delete(Vec<PathBuf>),
}

/// Lo que espera a que se confirme.
enum Pending {
    Delete(Vec<PathBuf>),
    Move(Vec<PathBuf>, PathBuf),
}

/// Lo que se está arrastrando.
struct Dragged(Vec<PathBuf>);

/// Explorador del proyecto: cabecera con acciones y árbol con iconos. Las carpetas se leen al desplegarlas.
pub struct FileTree {
    root: Option<PathBuf>,
    root_open: bool,
    expanded: HashSet<PathBuf>,
    children: HashMap<PathBuf, Vec<Entry>>,
    /// Fila resaltada: sigue al ratón y a las flechas.
    cursor: Option<PathBuf>,
    /// En una fila compactada, el tramo marcado con ← → (si no es el último).
    segment: Option<usize>,
    selected: HashSet<PathBuf>,
    /// De dónde parte el rango de Mayús.
    anchor: Option<PathBuf>,
    /// El teclado es del árbol: lo último que se pulsó fue él.
    keys: bool,
    /// Hay que traer a la vista la fila marcada.
    reveal: bool,
    naming: Option<NameField>,
    /// Archivos cortados o copiados, y si hay que moverlos.
    clip: Option<(Vec<PathBuf>, bool)>,
    /// Sobre qué elemento se abrió el menú.
    menu_on: Option<Entry>,
    asking: Option<(Confirm, Pending)>,
    events: Vec<TreeEvent>,
    read_at: f64,
    /// Color de lo que git ve cambiado, la letra de cada archivo y lo que ignora.
    colors: HashMap<PathBuf, Color32>,
    codes: HashMap<PathBuf, char>,
    ignored: Vec<PathBuf>,
}

impl Default for FileTree {
    fn default() -> Self {
        Self {
            root: None,
            root_open: true,
            expanded: HashSet::new(),
            children: HashMap::new(),
            cursor: None,
            segment: None,
            selected: HashSet::new(),
            anchor: None,
            keys: false,
            reveal: false,
            naming: None,
            clip: None,
            menu_on: None,
            asking: None,
            events: Vec::new(),
            read_at: 0.0,
            colors: HashMap::new(),
            codes: HashMap::new(),
            ignored: Vec::new(),
        }
    }
}

impl FileTree {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn set_root(&mut self, root: PathBuf) {
        *self = Self {
            root_open: storage::get(COLLAPSED_KEY).as_deref() != Some("1"),
            ..Self::default()
        };
        self.load(&root);
        self.root = Some(root);
    }

    fn load(&mut self, dir: &Path) {
        let mut entries: Vec<Entry> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if name == ".git" {
                            return None;
                        }
                        let path = e.path();
                        // `metadata` sigue los enlaces simbólicos; si está roto se trata como archivo.
                        let is_dir = std::fs::metadata(&path)
                            .map(|m| m.is_dir())
                            .unwrap_or(false);
                        Some(Entry { path, name, is_dir })
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Carpetas primero, luego por nombre sin distinguir mayúsculas.
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        self.children.insert(dir.to_path_buf(), entries);
    }

    /// Carpetas compactas: si una carpeta solo contiene otra carpeta (y nada más), van juntas en
    /// una fila («a / b»). Devuelve la cadena entera; la última es la que muestra su contenido.
    fn chain(&mut self, first: Entry) -> Vec<Entry> {
        let mut chain = vec![first];
        while let Some(last) = chain.last().filter(|e| e.is_dir) {
            let path = last.path.clone();
            if !self.children.contains_key(&path) {
                self.load(&path);
            }
            match self.children.get(&path).map(Vec::as_slice) {
                // Un enlace simbólico puede apuntar hacia arriba: no se sigue, para no dar vueltas.
                Some([only]) if only.is_dir && !only.path.is_symlink() => chain.push(only.clone()),
                _ => break,
            }
        }
        chain
    }

    pub fn set_git(
        &mut self,
        colors: HashMap<PathBuf, Color32>,
        codes: HashMap<PathBuf, char>,
        ignored: Vec<PathBuf>,
    ) {
        self.colors = colors;
        self.codes = codes;
        self.ignored = ignored;
    }

    pub fn take_events(&mut self) -> Vec<TreeEvent> {
        std::mem::take(&mut self.events)
    }

    /// Vuelve a leer del disco todo lo que está desplegado.
    pub fn reload(&mut self) {
        let dirs: Vec<PathBuf> = self.children.keys().cloned().collect();
        self.children.clear();
        for d in dirs {
            if self.expanded.contains(&d) || Some(&d) == self.root.as_ref() {
                self.load(&d);
            }
        }
        self.expanded.retain(|d| self.children.contains_key(d));
    }

    /// Dibuja cabecera y árbol; lo que pida el usuario queda en `take_events`.
    pub fn ui(&mut self, ui: &mut Ui, actions: &[Action]) {
        let Some(root) = self.root.clone() else {
            self.no_project(ui);
            return;
        };
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if now - self.read_at >= REFRESH && self.naming.is_none() {
            self.read_at = now;
            self.reload();
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(REFRESH));

        let area = ui.max_rect();
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.keys = ui.rect_contains_pointer(area);
            // Se le quita el teclado al editor o a la terminal.
            if self.keys && self.naming.is_none() {
                ctx.memory_mut(|m| {
                    if let Some(focused) = m.focused() {
                        m.surrender_focus(focused);
                    }
                });
            }
        }

        ui.spacing_mut().item_spacing.y = 0.0; // sin hueco entre la cabecera y el árbol
        // Los botones de la cabecera solo se ven con el ratón sobre el explorador (o creando algo).
        let hovered = ui.rect_contains_pointer(area) || self.naming.is_some();
        self.header(ui, &root, hovered, actions);
        if !self.root_open {
            return;
        }

        let rows = self.rows(&root);
        self.keyboard(&ctx, &root, &rows);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("file-tree")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if self.creating_in(&root) {
                    self.name_row(ui, 0);
                }
                if rows.is_empty() && self.naming.is_none() {
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(
                            egui::RichText::new(t("fs.emptyFolder"))
                                .size(11.0)
                                .color(MUTED.get()),
                        );
                    });
                }
                for row in &rows {
                    self.draw_row(ui, &root, row, &rows);
                }
                self.empty_space(ui, &root);
            });
        self.drag_label(&ctx);
        self.reveal = false;
    }

    fn no_project(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        let (row, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
        let row = row.shrink2(vec2(8.0, 0.0));
        if response.hovered() {
            ui.painter().rect_filled(row, 6.0, ACCENT_BG.get());
        }
        icon_open_folder(
            ui.painter(),
            pos2(row.left() + 18.0, row.center().y),
            ACCENT.get(),
        );
        ui.painter().text(
            pos2(row.left() + 34.0, row.center().y),
            Align2::LEFT_CENTER,
            t("m.dlg.openProject"),
            FontId::proportional(12.0),
            ACCENT.get(),
        );
        if response.clicked() {
            self.events.push(TreeEvent::OpenFolder);
        }
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            let text = t("fs.openProject");
            ui.label(egui::RichText::new(text).size(11.0).color(MUTED.get()));
        });
    }

    /// Las filas visibles, en orden.
    fn rows(&mut self, root: &Path) -> Vec<Row> {
        let mut rows = Vec::new();
        self.walk(root, 0, &mut rows);
        rows
    }

    fn walk(&mut self, dir: &Path, depth: usize, rows: &mut Vec<Row>) {
        for first in self.children.get(dir).cloned().unwrap_or_default() {
            let mut chain = self.chain(first);
            // Creando dentro de un tramo: la cadena se corta ahí para que el campo salga dentro.
            if let Some(i) = chain.iter().position(|e| self.creating_in(&e.path)) {
                chain.truncate(i + 1);
            }
            let row = Row { chain, depth };
            let entry = row.entry().clone();
            rows.push(row);
            if entry.is_dir && self.expanded.contains(&entry.path) {
                if !self.children.contains_key(&entry.path) {
                    self.load(&entry.path);
                }
                self.walk(&entry.path, depth + 1, rows);
            }
        }
    }

    fn creating_in(&self, dir: &Path) -> bool {
        matches!(&self.naming, Some(NameField { what: Naming::New { dir: d, .. }, .. }) if d == dir)
    }

    /// Nombre del proyecto (con flecha para plegarlo) y botones de acción a la derecha.
    fn header(&mut self, ui: &mut Ui, root: &Path, show_actions: bool, shown: &[Action]) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());

        // Botones, de derecha a izquierda.
        let mut x = rect.right() - 8.0;
        let actions: [(Action, &str, fn(&egui::Painter, Pos2, egui::Color32)); 5] = [
            (Action::OpenFolder, t("fs.openOther"), icon_open_folder),
            (Action::Collapse, t("fs.collapse"), icon_collapse),
            (Action::Refresh, t("fs.refresh"), icon_refresh),
            (Action::NewFolder, t("fs.newFolder"), icon_new_folder),
            (Action::NewFile, t("fs.newFile"), icon_new_file),
        ];
        for (i, (action, tip, paint)) in actions.iter().enumerate() {
            if !shown.contains(action) {
                continue;
            }
            let r = Rect::from_center_size(
                pos2(x - BUTTON / 2.0, rect.center().y),
                vec2(BUTTON, BUTTON),
            );
            x -= BUTTON;
            if !show_actions {
                continue;
            }
            let response = ui.interact(r, Id::unique(("tree-action", i)), Sense::click());
            let color = if response.hovered() {
                ui.painter().rect_filled(r, 6.0, ACCENT_BG.get());
                ACCENT.get()
            } else {
                MUTED.get()
            };
            paint(ui.painter(), r.center(), color);
            if response.on_hover_text(*tip).clicked() {
                match action {
                    Action::OpenFolder => self.events.push(TreeEvent::OpenFolder),
                    Action::Collapse => self.expanded.clear(),
                    Action::Refresh => self.reload(),
                    Action::NewFolder | Action::NewFile => {
                        self.new_in(root.to_path_buf(), *action == Action::NewFolder);
                    }
                }
            }
        }

        // Flecha + nombre (en negrita) del proyecto.
        let label = ui
            .painter()
            .layout_no_wrap(name, FontId::proportional(12.0), TEXT.get());
        let title = Rect::from_min_size(
            pos2(rect.left() + 12.0, rect.center().y - 11.0),
            vec2((label.size().x + 28.0).min(x - rect.left() - 16.0), 22.0),
        );
        let response = ui.interact(title, Id::unique("tree-root"), Sense::click());
        let hovered = response.hovered();
        chevron(
            ui.painter(),
            pos2(title.left() + 8.0, title.center().y),
            self.root_open,
            MUTED.get(),
        );
        let color = if hovered { ACCENT.get() } else { TEXT.get() };
        let galley = ui.painter().layout_no_wrap(
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            FontId::proportional(12.0),
            color,
        );
        ui.painter().galley(
            pos2(
                title.left() + 18.0,
                title.center().y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
        // Falso negrita: el texto se dibuja dos veces con medio píxel de desfase.
        let bold = ui.painter().layout_no_wrap(
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            FontId::proportional(12.0),
            color,
        );
        ui.painter().galley(
            pos2(title.left() + 18.5, title.center().y - bold.size().y / 2.0),
            bold,
            color,
        );
        if response.on_hover_text(root.display().to_string()).clicked() {
            self.root_open = !self.root_open;
            storage::set(COLLAPSED_KEY, if self.root_open { "0" } else { "1" });
        }
    }

    /// Abre `dir` y pone en él el campo para nombrar algo nuevo.
    fn new_in(&mut self, dir: PathBuf, is_dir: bool) {
        self.root_open = true;
        if Some(dir.as_path()) != self.root.as_deref() {
            self.load(&dir);
            self.expanded.insert(dir.clone());
        }
        self.naming = Some(NameField {
            what: Naming::New { dir, is_dir },
            name: String::new(),
            fresh: true,
        });
    }

    /// El campo de nombre, en su sitio del árbol: Enter confirma, Esc o salir de él cancela.
    fn name_row(&mut self, ui: &mut Ui, depth: usize) {
        let Some(field) = &mut self.naming else {
            return;
        };
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
        let x = rect.left() + 20.0 + depth as f32 * INDENT;
        let (is_dir, renaming) = match &field.what {
            Naming::New { is_dir, .. } => (*is_dir, false),
            Naming::Rename { is_dir, .. } => (*is_dir, true),
        };
        let icon_left = x + 14.0 + 4.0;
        if let Some(src) = icons::source(&field.name, is_dir, false, false) {
            Image::new(src)
                .fit_to_exact_size(vec2(ICON, ICON))
                .paint_at(
                    ui,
                    Rect::from_min_size(
                        pos2(icon_left, rect.center().y - ICON / 2.0),
                        vec2(ICON, ICON),
                    ),
                );
        }
        let input = Rect::from_min_max(
            pos2(icon_left + ICON + 4.0, rect.top() + 2.0),
            pos2(rect.right() - 8.0, rect.bottom() - 2.0),
        );
        let id = Id::unique("tree-name");
        let hint = if is_dir {
            t("fs.folderName")
        } else {
            t("fs.fileName")
        };
        let response = ui.put(
            input,
            TextEdit::singleline(&mut field.name)
                .id(id)
                .hint_text(hint)
                .font(FontId::proportional(12.0))
                .text_color(TEXT.get())
                .desired_width(input.width())
                .frame(
                    egui::Frame::NONE
                        .fill(overlay(20))
                        .corner_radius(3.0)
                        .inner_margin(egui::Margin::symmetric(6, 1)),
                ),
        );
        if field.fresh {
            response.request_focus();
            // Al renombrar queda marcado el nombre sin la extensión.
            if renaming {
                let stem = match field.name.rfind('.') {
                    Some(dot) if dot > 0 => field.name[..dot].chars().count(),
                    _ => field.name.chars().count(),
                };
                let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(stem),
                    )));
                state.store(ui.ctx(), id);
            }
            field.fresh = !response.has_focus();
            ui.ctx().request_repaint();
            return;
        }
        if !response.lost_focus() {
            return;
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let Some(field) = self.naming.take() else {
            return;
        };
        let name = field.name.trim();
        if enter && !name.is_empty() {
            self.apply_name(field.what, name);
        }
    }

    fn apply_name(&mut self, what: Naming, name: &str) {
        match what {
            Naming::New { dir, is_dir } => match files::create(&dir, name, is_dir) {
                Ok(path) => {
                    self.changed();
                    self.cursor = Some(path.clone());
                    if !is_dir {
                        self.events.push(TreeEvent::OpenFile(path));
                    }
                }
                Err(e) => self.events.push(TreeEvent::Error(e)),
            },
            Naming::Rename { path, .. } => match files::rename(&path, name) {
                Ok(to) => self.moved(path, to),
                Err(e) => self.events.push(TreeEvent::Error(e)),
            },
        }
    }

    fn changed(&mut self) {
        self.reload();
        self.events.push(TreeEvent::Changed);
    }

    /// Lo que estaba en `from` ahora está en `to`: las carpetas abiertas y las pestañas lo siguen.
    fn moved(&mut self, from: PathBuf, to: PathBuf) {
        if from == to {
            return;
        }
        let follow = |p: &PathBuf| match p.strip_prefix(&from) {
            Ok(rest) if rest.as_os_str().is_empty() => to.clone(),
            Ok(rest) => to.join(rest),
            Err(_) => p.clone(),
        };
        self.expanded = self.expanded.iter().map(follow).collect();
        for dir in self.expanded.clone() {
            self.load(&dir);
        }
        self.cursor = Some(to.clone());
        self.changed();
        self.events.push(TreeEvent::Renamed { from, to });
    }

    fn draw_row(&mut self, ui: &mut Ui, root: &Path, row: &Row, rows: &[Row]) {
        let entry = row.entry().clone();
        if let Some(NameField {
            what: Naming::Rename { path, .. },
            ..
        }) = &self.naming
            && *path == entry.path
        {
            self.name_row(ui, row.depth);
            return;
        }
        let open = entry.is_dir && self.expanded.contains(&entry.path);
        let (slot, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
        let response = ui.interact(
            slot,
            Id::unique(("tree-row", &entry.path)),
            Sense::click_and_drag(),
        );
        let area = slot.shrink2(vec2(4.0, 0.0));
        let folder = if entry.is_dir {
            entry.path.clone()
        } else {
            entry.path.parent().unwrap_or(root).to_path_buf()
        };

        // El resaltado sigue al ratón, y desde ahí siguen las flechas.
        if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            if self.cursor.as_ref() != Some(&entry.path) {
                self.segment = None;
            }
            self.cursor = Some(entry.path.clone());
        }
        let marked = self.cursor.as_ref() == Some(&entry.path);
        if marked {
            ui.painter().rect_filled(area, 4.0, ACCENT_BG.get());
            ui.painter().rect_stroke(
                area,
                4.0,
                Stroke::new(1.0, ACCENT.get().gamma_multiply(0.4)),
                StrokeKind::Inside,
            );
            if self.reveal {
                response.scroll_to_me(None);
            }
        }
        if self.selected.contains(&entry.path) {
            ui.painter()
                .rect_filled(area, 4.0, ACCENT.get().gamma_multiply(0.25));
        }
        if response.dnd_hover_payload::<Dragged>().is_some() {
            ui.painter()
                .rect_filled(area, 4.0, ACCENT.get().gamma_multiply(0.3));
        }

        // padding-left 14 + profundidad·12 · flecha (14) · icono (16) · nombre, con 6 px entre cada cosa.
        let x = slot.left() + 20.0 + row.depth as f32 * INDENT;
        let cy = slot.center().y;
        let ignored = self.ignored.iter().any(|i| entry.path.starts_with(i));
        let fade = |c: Color32| {
            if ignored { c.gamma_multiply(0.55) } else { c }
        };
        if entry.is_dir {
            chevron(ui.painter(), pos2(x + 7.0, cy), open, MUTED.get());
        }
        let icon_left = x + 14.0 + 4.0;
        if let Some(src) = icons::source(&entry.name, entry.is_dir, open, false) {
            Image::new(src)
                .tint(fade(Color32::WHITE))
                .fit_to_exact_size(vec2(ICON, ICON))
                .paint_at(
                    ui,
                    Rect::from_min_size(pos2(icon_left, cy - ICON / 2.0), vec2(ICON, ICON)),
                );
        }

        // La letra de git a la derecha; las carpetas, un punto.
        let color = self.colors.get(&entry.path).copied();
        let mut right = area.right() - 6.0;
        if let Some(color) = color {
            let code = self.codes.get(&entry.path);
            let (text, size) = match code {
                Some(c) => (c.to_string(), 11.0),
                None => ("●".to_owned(), 8.0),
            };
            let drawn = ui.painter().text(
                pos2(right, cy),
                Align2::RIGHT_CENTER,
                text,
                FontId::proportional(size),
                fade(color),
            );
            right = drawn.left() - 4.0;
        }

        let color = fade(color.unwrap_or(TEXT.get()));
        let clip = Rect::from_min_max(slot.min, pos2(right, slot.max.y));
        let painter = ui.painter_at(clip);
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let mut name_x = icon_left + ICON + 6.0;
        let mut over = None;
        let segment = self.segment.unwrap_or(row.chain.len() - 1);
        for (i, part) in row.chain.iter().enumerate() {
            if i > 0 {
                let sep = painter.text(
                    pos2(name_x + 2.0, cy),
                    Align2::LEFT_CENTER,
                    "/",
                    FontId::proportional(12.0),
                    MUTED.get().gamma_multiply(0.7),
                );
                name_x = sep.right() + 2.0;
            }
            let name = painter.text(
                pos2(name_x, cy),
                Align2::LEFT_CENTER,
                &part.name,
                FontId::proportional(12.0),
                color,
            );
            name_x = name.right();
            // En una fila compactada cada tramo se puede marcar por separado.
            if row.chain.len() > 1 {
                let hovered = response.hovered()
                    && pointer.is_some_and(|p| name.expand2(vec2(2.0, 4.0)).contains(p));
                if hovered {
                    over = Some(part.clone());
                }
                if hovered || (marked && i == segment) {
                    let line = Stroke::new(1.0, if marked { ACCENT.get() } else { color });
                    painter.hline(name.x_range(), name.bottom(), line);
                }
            }
        }

        if response.drag_started() {
            let group = self.targets(&entry, rows);
            response.dnd_set_drag_payload(Dragged(files::outermost(&group)));
        }
        if let Some(dragged) = response.dnd_release_payload::<Dragged>() {
            self.ask_move(&dragged.0, folder);
        }
        if response.secondary_clicked() {
            self.menu_on = Some(over.unwrap_or_else(|| entry.clone()));
            self.cursor = Some(entry.path.clone());
        }
        if response.clicked() {
            self.click(ui, row, rows);
        }
        self.row_menu(&response, root, rows);
        response.on_hover_text(entry.path.display().to_string());
    }

    fn click(&mut self, ui: &Ui, row: &Row, rows: &[Row]) {
        let path = row.entry().path.clone();
        let modifiers = ui.input(|i| i.modifiers);
        if modifiers.shift {
            self.select_to(&path, rows);
        } else if modifiers.command {
            if !self.selected.remove(&path) {
                self.selected.insert(path.clone());
            }
            self.anchor = Some(path.clone());
            self.cursor = Some(path);
        } else {
            self.selected.clear();
            self.anchor = None;
            self.activate(row);
        }
    }

    /// Abre un archivo o despliega una carpeta (toda su cadena a la vez).
    fn activate(&mut self, row: &Row) {
        let entry = row.entry();
        self.cursor = Some(entry.path.clone());
        if !entry.is_dir {
            self.events.push(TreeEvent::OpenFile(entry.path.clone()));
            return;
        }
        let open = self.expanded.contains(&entry.path);
        for part in &row.chain {
            if open {
                self.expanded.remove(&part.path);
            } else {
                self.expanded.insert(part.path.clone());
            }
        }
    }

    /// Selecciona desde el ancla (o la fila marcada) hasta `path`, ambas incluidas.
    fn select_to(&mut self, path: &Path, rows: &[Row]) {
        let from = self
            .anchor
            .clone()
            .or_else(|| self.cursor.clone())
            .unwrap_or_else(|| path.to_path_buf());
        let index = |p: &Path| rows.iter().position(|r| r.entry().path == p);
        let (Some(a), Some(b)) = (index(&from), index(path)) else {
            return;
        };
        self.selected = rows[a.min(b)..=a.max(b)]
            .iter()
            .map(|r| r.entry().path.clone())
            .collect();
        self.anchor = Some(from);
        self.cursor = Some(path.to_path_buf());
    }

    fn selection(&self, rows: &[Row]) -> Vec<PathBuf> {
        rows.iter()
            .map(|r| r.entry().path.clone())
            .filter(|p| self.selected.contains(p))
            .collect()
    }

    /// A qué afecta una acción: a toda la selección si el elemento es parte de ella, o solo a él.
    fn targets(&self, entry: &Entry, rows: &[Row]) -> Vec<PathBuf> {
        if self.selected.len() > 1 && self.selected.contains(&entry.path) {
            self.selection(rows)
        } else {
            vec![entry.path.clone()]
        }
    }

    fn row_menu(&mut self, response: &Response, root: &Path, rows: &[Row]) {
        let mut command = None;
        response.context_menu(|ui| {
            ui.set_width(210.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let Some(entry) = &self.menu_on else {
                return;
            };
            let item = |ui: &mut Ui, icon, text: &str| menu::icon_item(ui, icon, text).clicked();
            let relative = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
            let targets = self.targets(entry, rows);
            if targets.len() > 1 {
                if item(ui, icon!("cut"), t("fs.cut")) {
                    command = Some(Command::Cut(targets.clone()));
                }
                if item(ui, icon!("copy"), t("fs.copyEntry")) {
                    command = Some(Command::Copy(targets.clone()));
                }
                if item(
                    ui,
                    icon!("link"),
                    &tv("fs.copyMany", &[("n", &targets.len().to_string())]),
                ) {
                    let lines: Vec<String> = targets.iter().map(|p| relative(p)).collect();
                    command = Some(Command::CopyText(lines.join("\n")));
                }
                menu::separator(ui);
                if menu::danger_item(
                    ui,
                    icon!("delete"),
                    &tv("fs.deleteMany", &[("n", &targets.len().to_string())]),
                )
                .clicked()
                {
                    command = Some(Command::Delete(targets));
                }
                return;
            }
            let folder = if entry.is_dir {
                entry.path.clone()
            } else {
                entry.path.parent().unwrap_or(root).to_path_buf()
            };
            if item(ui, icon!("new_file"), t("fs.newFile")) {
                command = Some(Command::New(folder.clone(), false));
            }
            if item(ui, icon!("new_folder"), t("fs.newFolder")) {
                command = Some(Command::New(folder.clone(), true));
            }
            menu::separator(ui);
            if item(ui, icon!("cut"), t("fs.cut")) {
                command = Some(Command::Cut(targets.clone()));
            }
            if item(ui, icon!("copy"), t("fs.copyEntry")) {
                command = Some(Command::Copy(targets.clone()));
            }
            if self.clip.is_some() && item(ui, icon!("paste"), t("fs.paste")) {
                command = Some(Command::Paste(folder));
            }
            if item(ui, icon!("copy"), t("fs.copyPath")) {
                command = Some(Command::CopyText(entry.path.display().to_string()));
            }
            if item(ui, icon!("link"), t("fs.copyRelative")) {
                command = Some(Command::CopyText(relative(&entry.path)));
            }
            menu::separator(ui);
            if item(ui, icon!("rename"), t("fs.rename")) {
                command = Some(Command::Rename(entry.path.clone(), entry.is_dir));
            }
            if menu::danger_item(ui, icon!("delete"), t("fs.delete")).clicked() {
                command = Some(Command::Delete(targets));
            }
        });
        if let Some(command) = command {
            self.run(&response.ctx, command);
        }
    }

    /// El hueco bajo el árbol: clic (o clic derecho) para crear en la raíz, y destino al arrastrar.
    fn empty_space(&mut self, ui: &mut Ui, root: &Path) {
        let height = ui.available_height().max(32.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let response = ui.interact(rect, Id::unique("tree-empty"), Sense::click());
        if response.dnd_hover_payload::<Dragged>().is_some() {
            ui.painter().rect_stroke(
                rect.shrink(4.0),
                4.0,
                Stroke::new(1.0, ACCENT.get().gamma_multiply(0.4)),
                StrokeKind::Inside,
            );
        }
        if let Some(dragged) = response.dnd_release_payload::<Dragged>() {
            self.ask_move(&dragged.0, root.to_path_buf());
        }
        let mut command = None;
        let clicked = response.clicked() || response.secondary_clicked();
        egui::Popup::context_menu(&response)
            .open_memory(clicked.then_some(SetOpenCommand::Bool(true)))
            .show(|ui| {
                ui.set_width(210.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                if menu::icon_item(ui, icon!("new_file"), t("fs.newFile")).clicked() {
                    command = Some(Command::New(root.to_path_buf(), false));
                }
                if menu::icon_item(ui, icon!("new_folder"), t("fs.newFolder")).clicked() {
                    command = Some(Command::New(root.to_path_buf(), true));
                }
                if self.clip.is_some() {
                    menu::separator(ui);
                    if menu::icon_item(ui, icon!("paste"), t("fs.paste")).clicked() {
                        command = Some(Command::Paste(root.to_path_buf()));
                    }
                }
            });
        if let Some(command) = command {
            self.run(ui.ctx(), command);
        }
    }

    fn drag_label(&self, ctx: &egui::Context) {
        let Some(dragged) = egui::DragAndDrop::payload::<Dragged>(ctx) else {
            return;
        };
        let Some(pointer) = ctx.pointer_latest_pos() else {
            return;
        };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let text = match dragged.0.as_slice() {
            [one] => one
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            many => tv("fs.copyElements", &[("n", &many.len().to_string())]),
        };
        let layer = egui::LayerId::new(egui::Order::Tooltip, Id::unique("tree-drag"));
        let painter = ctx.layer_painter(layer);
        let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), TEXT.get());
        let at = Rect::from_min_size(pointer + vec2(12.0, 8.0), galley.size() + vec2(16.0, 8.0));
        painter.rect_filled(at, 5.0, ACCENT_BG.get());
        painter.galley(at.min + vec2(8.0, 4.0), galley, TEXT.get());
    }

    /// ↑↓ mueven, → abre, ← cierra o sube, Enter abre, Supr borra, Ctrl+C/X/V copian y pegan.
    fn keyboard(&mut self, ctx: &egui::Context, root: &Path, rows: &[Row]) {
        let busy = !self.keys
            || self.naming.is_some()
            || self.asking.is_some()
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|m| m.focused().is_some() || m.top_modal_layer().is_some());
        if busy {
            return;
        }
        let found = rows
            .iter()
            .position(|r| Some(&r.entry().path) == self.cursor.as_ref());
        let current = found.map(|i| &rows[i]);
        // En una fila compactada las acciones van al tramo marcado.
        let target = current.map(|r| {
            let i = self.segment.unwrap_or(r.chain.len() - 1);
            r.chain[i.min(r.chain.len() - 1)].clone()
        });
        let chosen = |tree: &Self| {
            if tree.selected.is_empty() {
                target.iter().map(|e| e.path.clone()).collect()
            } else {
                tree.selection(rows)
            }
        };

        let (copy, cut, paste) = ctx.input(|i| {
            let has = |f: fn(&egui::Event) -> bool| i.events.iter().any(f);
            (
                has(|e| matches!(e, egui::Event::Copy)),
                has(|e| matches!(e, egui::Event::Cut)),
                has(|e| matches!(e, egui::Event::Paste(_))),
            )
        });
        if copy || cut {
            let paths: Vec<PathBuf> = chosen(self);
            if !paths.is_empty() {
                let command = if cut {
                    Command::Cut(paths)
                } else {
                    Command::Copy(paths)
                };
                self.run(ctx, command);
            }
        }
        if paste {
            let folder = target
                .as_ref()
                .and_then(|e| {
                    if e.is_dir {
                        Some(e.path.clone())
                    } else {
                        e.path.parent().map(Path::to_path_buf)
                    }
                })
                .unwrap_or_else(|| root.to_path_buf());
            self.run(ctx, Command::Paste(folder));
        }

        let press =
            |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        // Con Mayús primero: `consume_key` sin modificadores también la aceptaría.
        let extend_down = press(Modifiers::SHIFT, Key::ArrowDown);
        let extend_up = press(Modifiers::SHIFT, Key::ArrowUp);
        if extend_down || extend_up {
            let i = match found {
                Some(i) if extend_down => i + 1,
                Some(i) => i.saturating_sub(1),
                None => 0,
            };
            if let Some(row) = rows.get(i.min(rows.len().saturating_sub(1))) {
                self.select_to(&row.entry().path.clone(), rows);
                self.reveal = true;
            }
            return;
        }
        if press(Modifiers::NONE, Key::Delete) {
            let paths: Vec<PathBuf> = chosen(self);
            if !paths.is_empty() {
                self.run(ctx, Command::Delete(paths));
            }
            return;
        }
        if press(Modifiers::NONE, Key::Escape) {
            self.selected.clear();
            return;
        }

        let down = press(Modifiers::NONE, Key::ArrowDown);
        let up = press(Modifiers::NONE, Key::ArrowUp);
        let right = press(Modifiers::NONE, Key::ArrowRight);
        let left = press(Modifiers::NONE, Key::ArrowLeft);
        let enter = press(Modifiers::NONE, Key::Enter);
        if !(down || up || right || left || enter) {
            return;
        }
        self.selected.clear();
        self.reveal = true;
        let mut go = None;
        if down {
            go = Some(found.map_or(0, |i| i + 1));
        } else if up {
            go = Some(found.map_or(0, |i| i.saturating_sub(1)));
        } else if let (Some(i), Some(row)) = (found, current) {
            let last = row.chain.len() - 1;
            let segment = self.segment.unwrap_or(last);
            let entry = row.entry();
            let open = self.expanded.contains(&entry.path);
            if enter {
                self.activate(row);
            } else if right && segment < last {
                self.segment = (segment + 1 < last).then_some(segment + 1);
            } else if right && entry.is_dir {
                if open {
                    go = Some(i + 1);
                } else {
                    self.activate(row);
                }
            } else if left && segment > 0 {
                self.segment = Some(segment - 1);
            } else if left && entry.is_dir && open {
                self.activate(row);
            } else if left {
                go = rows[..i].iter().rposition(|r| r.depth < row.depth);
            }
        }
        if let Some(i) = go
            && let Some(row) = rows.get(i.min(rows.len().saturating_sub(1)))
        {
            self.cursor = Some(row.entry().path.clone());
            self.segment = None;
        }
    }

    fn run(&mut self, ctx: &egui::Context, command: Command) {
        self.keys = true;
        match command {
            Command::New(dir, is_dir) => self.new_in(dir, is_dir),
            Command::Cut(paths) => self.clip = Some((files::outermost(&paths), true)),
            Command::Copy(paths) => self.clip = Some((files::outermost(&paths), false)),
            Command::Paste(dir) => self.paste(&dir),
            Command::CopyText(text) => ctx.copy_text(text),
            Command::Rename(path, is_dir) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.naming = Some(NameField {
                    what: Naming::Rename { path, is_dir },
                    name,
                    fresh: true,
                });
            }
            Command::Delete(paths) => self.ask_delete(&files::outermost(&paths)),
        }
        ctx.request_repaint();
    }

    /// Cortar mueve (y vacía el portapapeles); copiar duplica sin pisar nada.
    fn paste(&mut self, dir: &Path) {
        let Some((paths, cut)) = self.clip.clone() else {
            return;
        };
        if cut {
            self.move_all(&paths, dir);
            self.clip = None;
            return;
        }
        for path in &paths {
            if let Err(e) = files::copy_into(path, dir) {
                self.events.push(TreeEvent::Error(e));
            }
        }
        self.show_folder(dir);
        self.changed();
    }

    fn show_folder(&mut self, dir: &Path) {
        if Some(dir) != self.root.as_deref() {
            self.load(dir);
            self.expanded.insert(dir.to_path_buf());
        }
    }

    fn move_all(&mut self, paths: &[PathBuf], dir: &Path) {
        self.show_folder(dir);
        for path in paths {
            match files::move_into(path, dir) {
                Ok(to) => self.moved(path.clone(), to),
                Err(e) => self.events.push(TreeEvent::Error(e)),
            }
        }
        self.selected.clear();
    }

    fn ask_move(&mut self, paths: &[PathBuf], dir: PathBuf) {
        // Lo que ya está ahí no hace falta preguntarlo.
        let paths: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.parent() != Some(&dir) && **p != dir)
            .cloned()
            .collect();
        let name = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let dest = match self.root.as_deref().and_then(|r| dir.strip_prefix(r).ok()) {
            Some(rest) if !rest.as_os_str().is_empty() => rest.display().to_string(),
            _ => name(&dir),
        };
        let message = match paths.as_slice() {
            [] => return,
            [one] => tv("fs.moveOne", &[("name", &name(one)), ("dest", &dest)]),
            many => tv(
                "fs.moveMany",
                &[("n", &many.len().to_string()), ("dest", &dest)],
            ),
        };
        let question = Confirm::new(message, t("fs.move")).title(t("fs.move"));
        self.asking = Some((question, Pending::Move(paths, dir)));
    }

    fn ask_delete(&mut self, paths: &[PathBuf]) {
        let message = match paths {
            [] => return,
            [one] => {
                let name = one
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let contents = if one.is_dir() {
                    t("fs.andContents")
                } else {
                    ""
                };
                tv("fs.trashOnly", &[("name", &name), ("contents", contents)])
            }
            many => tv("fs.trashMany", &[("n", &many.len().to_string())]),
        };
        let question = Confirm::new(message, t("fs.delete"))
            .title(t("fs.delete"))
            .danger();
        self.asking = Some((question, Pending::Delete(paths.to_vec())));
    }

    /// La pregunta pendiente; se llama cada fotograma, se vea o no el explorador.
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some((question, _)) = &mut self.asking else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        let Some((_, pending)) = self.asking.take() else {
            return;
        };
        self.keys = true;
        if answer != Answer::Accept {
            return;
        }
        match pending {
            Pending::Move(paths, dir) => self.move_all(&paths, &dir),
            Pending::Delete(paths) => {
                for path in paths {
                    match files::trash(&path) {
                        Ok(()) => self.events.push(TreeEvent::Removed(path)),
                        Err(e) => self.events.push(TreeEvent::Error(e)),
                    }
                }
                self.selected.clear();
                self.changed();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, tree: &mut FileTree, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 500.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            tree.ui(ui, Action::ALL);
            tree.dialogs(ui.ctx());
        });
        output.textures_delta.clear();
    }

    fn key(key: Key) -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    }

    fn click(at: Pos2, button: egui::PointerButton) -> [Vec<egui::Event>; 3] {
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        [
            vec![egui::Event::PointerMoved(at)],
            vec![press(true)],
            vec![press(false)],
        ]
    }

    #[test]
    fn mouse_and_keyboard_drive_the_tree() {
        let root = std::env::temp_dir().join(format!("tutti-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "").unwrap();
        std::fs::write(root.join("src/lib.rs"), "").unwrap();
        std::fs::write(root.join("README.md"), "").unwrap();

        let ctx = egui::Context::default();
        let mut tree = FileTree::default();
        tree.set_root(root.clone());
        tree.root_open = true;
        frame(&ctx, &mut tree, Vec::new());

        // Clic en la primera fila (la carpeta «src»): se despliega.
        for events in click(pos2(100.0, 34.0), egui::PointerButton::Primary) {
            frame(&ctx, &mut tree, events);
        }
        assert!(tree.expanded.contains(&root.join("src")));
        assert!(tree.keys);

        // ↓ y Enter abren el archivo de debajo.
        frame(&ctx, &mut tree, key(Key::ArrowDown));
        frame(&ctx, &mut tree, key(Key::Enter));
        let opened = tree
            .take_events()
            .into_iter()
            .any(|e| matches!(e, TreeEvent::OpenFile(p) if p == root.join("src/lib.rs")));
        assert!(opened);

        // Supr pregunta antes y Esc lo cancela sin borrar nada.
        frame(&ctx, &mut tree, key(Key::Delete));
        assert!(tree.asking.is_some());
        for _ in 0..3 {
            frame(&ctx, &mut tree, Vec::new());
        }
        frame(&ctx, &mut tree, key(Key::Escape));
        assert!(tree.asking.is_none());
        assert!(root.join("src/lib.rs").is_file());

        // Clic derecho: se abre el menú de la fila.
        for events in click(pos2(100.0, 58.0), egui::PointerButton::Secondary) {
            frame(&ctx, &mut tree, events);
        }
        frame(&ctx, &mut tree, Vec::new());
        assert!(egui::Popup::is_any_open(&ctx));

        // Renombrar una carpeta abierta la deja abierta y avisa a las pestañas.
        tree.apply_name(
            Naming::Rename {
                path: root.join("src"),
                is_dir: true,
            },
            "code",
        );
        assert!(tree.expanded.contains(&root.join("code")));
        let renamed = tree
            .take_events()
            .into_iter()
            .any(|e| matches!(e, TreeEvent::Renamed { to, .. } if to == root.join("code")));
        assert!(renamed);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
