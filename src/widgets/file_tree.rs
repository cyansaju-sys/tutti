use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align2, FontId, Id, Image, Key, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

use crate::icons;
use crate::theme::{ACCENT, ACCENT_BG, MUTED, TEXT, overlay};

const ROW_HEIGHT: f32 = 24.0;
const INDENT: f32 = 12.0;
/// Tamaño de los iconos de archivo y carpeta: el del texto del título.
const ICON: f32 = 14.0;
const HEADER_HEIGHT: f32 = 22.0;
const BUTTON: f32 = 26.0;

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
}

/// Nombre que se está escribiendo para un archivo o carpeta nuevos (en la raíz del proyecto).
struct Creating {
    is_dir: bool,
    name: String,
    error: Option<String>,
}

/// Explorador del proyecto: cabecera con acciones y árbol con iconos. Las carpetas se leen al desplegarlas.
pub struct FileTree {
    root: Option<PathBuf>,
    root_open: bool,
    expanded: HashSet<PathBuf>,
    children: HashMap<PathBuf, Vec<Entry>>,
    /// Fila resaltada: sigue al ratón.
    cursor: Option<PathBuf>,
    creating: Option<Creating>,
}

impl Default for FileTree {
    fn default() -> Self {
        Self {
            root: None,
            root_open: true,
            expanded: HashSet::new(),
            children: HashMap::new(),
            cursor: None,
            creating: None,
        }
    }
}

impl FileTree {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn set_root(&mut self, root: PathBuf) {
        self.expanded.clear();
        self.children.clear();
        self.cursor = None;
        self.creating = None;
        self.root_open = true;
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

    /// Vuelve a leer del disco todo lo que está desplegado.
    fn reload(&mut self) {
        let dirs: Vec<PathBuf> = self.children.keys().cloned().collect();
        self.children.clear();
        for d in dirs {
            if self.expanded.contains(&d) || Some(&d) == self.root.as_ref() {
                self.load(&d);
            }
        }
        self.expanded.retain(|d| self.children.contains_key(d));
    }

    /// Dibuja cabecera y árbol; devuelve lo que haya pedido el usuario.
    pub fn ui(&mut self, ui: &mut Ui, _selected: Option<&Path>) -> Option<TreeEvent> {
        let root = self.root.clone()?;
        let mut event = None;
        ui.spacing_mut().item_spacing.y = 0.0; // sin hueco entre la cabecera y el árbol
        // Los botones de la cabecera solo se ven con el ratón sobre el explorador (o creando algo).
        let hovered = ui.rect_contains_pointer(ui.max_rect()) || self.creating.is_some();
        self.header(ui, &root, hovered, &mut event);

        if self.root_open {
            ScrollArea::both()
                .auto_shrink([false, false])
                .id_salt("file-tree")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if self.creating.is_some() {
                        self.create_row(ui, &root, &mut event);
                    }
                    self.dir_rows(ui, &root, 0, &mut event);
                    ui.add_space(8.0);
                });
        }
        event
    }

    /// Nombre del proyecto (con flecha para plegarlo) y botones de acción a la derecha.
    fn header(
        &mut self,
        ui: &mut Ui,
        root: &Path,
        show_actions: bool,
        event: &mut Option<TreeEvent>,
    ) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());

        // Botones, de derecha a izquierda.
        let mut x = rect.right() - 8.0;
        let actions: [(&str, fn(&egui::Painter, Pos2, egui::Color32)); 5] = [
            ("Abrir otra carpeta", icon_open_folder),
            ("Contraer carpetas", icon_collapse),
            ("Actualizar", icon_refresh),
            ("Nueva carpeta", icon_new_folder),
            ("Nuevo archivo", icon_new_file),
        ];
        for (i, (tip, paint)) in actions.iter().enumerate() {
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
                ui.painter().rect_filled(r, 6.0, ACCENT_BG);
                ACCENT
            } else {
                MUTED
            };
            paint(ui.painter(), r.center(), color);
            if response.on_hover_text(*tip).clicked() {
                match i {
                    0 => *event = Some(TreeEvent::OpenFolder),
                    1 => self.expanded.clear(),
                    2 => self.reload(),
                    3 | 4 => {
                        self.root_open = true;
                        self.creating = Some(Creating {
                            is_dir: i == 3,
                            name: String::new(),
                            error: None,
                        });
                    }
                    _ => {}
                }
            }
        }

        // Flecha + nombre (en negrita) del proyecto.
        let label = ui
            .painter()
            .layout_no_wrap(name, FontId::proportional(12.0), TEXT);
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
            MUTED,
        );
        let color = if hovered { ACCENT } else { TEXT };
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
        }
    }

    /// Fila con el campo de texto para el nombre del archivo o carpeta nuevos.
    fn create_row(&mut self, ui: &mut Ui, root: &Path, event: &mut Option<TreeEvent>) {
        let Some(creating) = self.creating.as_mut() else {
            return;
        };
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width().max(200.0), ROW_HEIGHT),
            Sense::hover(),
        );
        let x = rect.left() + 20.0;
        let icon = icons::source("", creating.is_dir, false, false);
        if let Some(src) = icon {
            Image::new(src)
                .fit_to_exact_size(vec2(ICON, ICON))
                .paint_at(
                    ui,
                    Rect::from_min_size(
                        pos2(x + 14.0 + 6.0, rect.center().y - ICON / 2.0),
                        vec2(ICON, ICON),
                    ),
                );
        }
        let input = Rect::from_min_max(
            pos2(x + 14.0 + 6.0 + ICON + 6.0, rect.top() + 2.0),
            pos2(rect.right() - 8.0, rect.bottom() - 2.0),
        );
        let edit_id = Id::unique("tree-create");
        let response = ui.put(
            input,
            TextEdit::singleline(&mut creating.name)
                .id(edit_id)
                .font(FontId::proportional(12.0))
                .text_color(TEXT)
                .frame(egui::Frame::NONE.fill(overlay(20)).corner_radius(3.0))
                .margin(egui::Margin::symmetric(6, 1)),
        );
        if !response.has_focus() && !response.lost_focus() {
            response.request_focus();
        }
        if let Some(error) = &creating.error {
            ui.painter().text(
                pos2(input.left(), rect.bottom() + 2.0),
                Align2::LEFT_TOP,
                error,
                FontId::proportional(11.0),
                crate::theme::DANGER,
            );
        }

        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if escape || (response.lost_focus() && !enter) {
            self.creating = None;
            return;
        }
        if enter {
            let name = creating.name.trim().to_owned();
            if name.is_empty() {
                self.creating = None;
                return;
            }
            let target = root.join(&name);
            let result = if target.exists() {
                Err("Ya existe".to_owned())
            } else if creating.is_dir {
                std::fs::create_dir_all(&target).map_err(|e| e.to_string())
            } else {
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::File::create_new(&target)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            };
            match result {
                Ok(()) => {
                    let is_dir = creating.is_dir;
                    self.creating = None;
                    self.reload();
                    if !is_dir {
                        *event = Some(TreeEvent::OpenFile(target));
                    }
                }
                Err(e) => {
                    creating.error = Some(e);
                    response.request_focus();
                }
            }
        }
    }

    fn dir_rows(&mut self, ui: &mut Ui, dir: &Path, depth: usize, event: &mut Option<TreeEvent>) {
        let entries = self.children.get(dir).cloned().unwrap_or_default();
        if entries.is_empty() && depth == 0 && self.creating.is_none() {
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(egui::RichText::new("Carpeta vacía").size(11.0).color(MUTED));
            });
        }
        for entry in entries {
            let open = entry.is_dir && self.expanded.contains(&entry.path);
            let (slot, response) = ui.allocate_exact_size(
                vec2(ui.available_width().max(200.0), ROW_HEIGHT),
                Sense::click(),
            );
            let row = slot.shrink2(vec2(4.0, 0.0));
            if response.hovered() {
                self.cursor = Some(entry.path.clone());
            }
            if self.cursor.as_deref() == Some(entry.path.as_path()) && response.hovered() {
                ui.painter().rect_filled(row, 4.0, ACCENT_BG);
                ui.painter().rect_stroke(
                    row,
                    4.0,
                    Stroke::new(1.0, ACCENT.gamma_multiply(0.4)),
                    StrokeKind::Inside,
                );
            }

            // padding-left 14 + profundidad·12 · flecha (14) · icono (16) · nombre, con 6 px entre cada cosa.
            let x = slot.left() + 20.0 + depth as f32 * INDENT;
            let cy = slot.center().y;
            if entry.is_dir {
                chevron(ui.painter(), pos2(x + 7.0, cy), open, MUTED);
            }
            let icon_left = x + 14.0 + 4.0;
            if let Some(src) = icons::source(&entry.name, entry.is_dir, open, false) {
                Image::new(src)
                    .fit_to_exact_size(vec2(ICON, ICON))
                    .paint_at(
                        ui,
                        Rect::from_min_size(pos2(icon_left, cy - ICON / 2.0), vec2(ICON, ICON)),
                    );
            }
            ui.painter().text(
                pos2(icon_left + ICON + 6.0, cy),
                Align2::LEFT_CENTER,
                &entry.name,
                FontId::proportional(12.0),
                TEXT,
            );

            let response = response.on_hover_text(entry.path.display().to_string());
            if response.clicked() {
                if entry.is_dir {
                    if open {
                        self.expanded.remove(&entry.path);
                    } else {
                        if !self.children.contains_key(&entry.path) {
                            self.load(&entry.path);
                        }
                        self.expanded.insert(entry.path.clone());
                    }
                } else {
                    *event = Some(TreeEvent::OpenFile(entry.path.clone()));
                }
            }
            if open {
                self.dir_rows(ui, &entry.path, depth + 1, event);
            }
        }
    }
}

/// Flechita de carpeta (▸ cerrada, ▾ abierta), dibujada con trazos.
fn chevron(painter: &egui::Painter, c: Pos2, open: bool, color: egui::Color32) {
    let stroke = Stroke::new(1.3, color);
    let (a, b, d) = if open {
        (
            pos2(c.x - 3.0, c.y - 1.5),
            pos2(c.x, c.y + 1.5),
            pos2(c.x + 3.0, c.y - 1.5),
        )
    } else {
        (
            pos2(c.x - 1.5, c.y - 3.0),
            pos2(c.x + 1.5, c.y),
            pos2(c.x - 1.5, c.y + 3.0),
        )
    };
    painter.line_segment([a, b], stroke);
    painter.line_segment([b, d], stroke);
}

/// Los iconos de los botones se dibujaron para 16 px; se escalan al tamaño de los de las filas.
const ICON_SCALE: f32 = ICON / 16.0;

fn sc(x: f32, y: f32) -> egui::Vec2 {
    vec2(x * ICON_SCALE, y * ICON_SCALE)
}

fn s(color: egui::Color32) -> Stroke {
    Stroke::new(1.3, color)
}

fn plus(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    p.line_segment([c + sc(-2.5, 0.0), c + sc(2.5, 0.0)], s(color));
    p.line_segment([c + sc(0.0, -2.5), c + sc(0.0, 2.5)], s(color));
}

fn icon_new_file(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let pts = vec![
        c + sc(-4.5, -6.0),
        c + sc(1.5, -6.0),
        c + sc(5.0, -2.5),
        c + sc(5.0, 6.0),
        c + sc(-4.5, 6.0),
    ];
    p.add(egui::Shape::closed_line(pts, s(color)));
    plus(p, c + sc(0.0, 1.5), color);
}

fn icon_new_folder(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let pts = vec![
        c + sc(-6.5, -4.5),
        c + sc(-2.5, -4.5),
        c + sc(-1.0, -2.5),
        c + sc(6.5, -2.5),
        c + sc(6.5, 5.0),
        c + sc(-6.5, 5.0),
    ];
    p.add(egui::Shape::closed_line(pts, s(color)));
    plus(p, c + sc(0.0, 1.5), color);
}

fn icon_refresh(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let r = 5.5 * ICON_SCALE;
    let pts: Vec<Pos2> = (0..=18)
        .map(|i| {
            let a = -0.4 + std::f32::consts::TAU * 0.82 * (i as f32 / 18.0);
            c + sc(r * a.cos(), r * a.sin())
        })
        .collect();
    let end = *pts.last().unwrap();
    p.add(egui::Shape::line(pts, s(color)));
    p.line_segment([end, end + sc(-3.0, -0.5)], s(color));
    p.line_segment([end, end + sc(0.5, -3.2)], s(color));
}

fn icon_collapse(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    // Dos flechas que se juntan hacia el centro.
    p.line_segment([c + sc(-4.0, -5.0), c + sc(0.0, -1.5)], s(color));
    p.line_segment([c + sc(0.0, -1.5), c + sc(4.0, -5.0)], s(color));
    p.line_segment([c + sc(-4.0, 5.0), c + sc(0.0, 1.5)], s(color));
    p.line_segment([c + sc(0.0, 1.5), c + sc(4.0, 5.0)], s(color));
}

fn icon_open_folder(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let back = vec![
        c + sc(-6.5, 4.5),
        c + sc(-6.5, -4.5),
        c + sc(-2.5, -4.5),
        c + sc(-1.0, -2.5),
        c + sc(4.5, -2.5),
        c + sc(4.5, -0.5),
    ];
    p.add(egui::Shape::line(back, s(color)));
    let front = vec![
        c + sc(-6.5, 4.5),
        c + sc(-4.0, -0.5),
        c + sc(7.0, -0.5),
        c + sc(4.5, 4.5),
    ];
    p.add(egui::Shape::closed_line(front, s(color)));
}
