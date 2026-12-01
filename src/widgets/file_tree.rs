use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use eframe::egui::{Align2, FontId, Pos2, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme::{ACCENT_BG, MUTED, TEXT, overlay};

const ROW_HEIGHT: f32 = 22.0;
const INDENT: f32 = 12.0;

#[derive(Clone)]
struct Entry {
    path: PathBuf,
    name: String,
    is_dir: bool,
}

/// Árbol de carpetas y archivos del proyecto. Las carpetas se leen al desplegarlas.
#[derive(Default)]
pub struct FileTree {
    root: Option<PathBuf>,
    expanded: HashSet<PathBuf>,
    children: HashMap<PathBuf, Vec<Entry>>,
}

impl FileTree {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn set_root(&mut self, root: PathBuf) {
        self.expanded.clear();
        self.children.clear();
        self.expanded.insert(root.clone());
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

    /// Dibuja el árbol y devuelve el archivo en el que se ha hecho clic, si lo hay.
    pub fn ui(&mut self, ui: &mut Ui, selected: Option<&Path>) -> Option<PathBuf> {
        let root = self.root.clone()?;
        let mut clicked = None;
        ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(4.0);
                self.dir_rows(ui, &root, 0, selected, &mut clicked);
                ui.add_space(8.0);
            });
        clicked
    }

    fn dir_rows(
        &mut self,
        ui: &mut Ui,
        dir: &Path,
        depth: usize,
        selected: Option<&Path>,
        clicked: &mut Option<PathBuf>,
    ) {
        let entries = self.children.get(dir).cloned().unwrap_or_default();
        for entry in entries {
            let open = entry.is_dir && self.expanded.contains(&entry.path);
            let (rect, response) = ui.allocate_exact_size(
                vec2(ui.available_width().max(200.0), ROW_HEIGHT),
                Sense::click(),
            );
            let is_selected = selected == Some(entry.path.as_path());
            if is_selected {
                ui.painter()
                    .rect_filled(rect.shrink2(vec2(4.0, 0.0)), 3.0, ACCENT_BG);
            } else if response.hovered() {
                ui.painter()
                    .rect_filled(rect.shrink2(vec2(4.0, 0.0)), 3.0, overlay(15));
            }

            let x = rect.left() + 10.0 + depth as f32 * INDENT;
            if entry.is_dir {
                chevron(ui, pos2(x + 4.0, rect.center().y), open);
            }
            ui.painter().text(
                pos2(x + 14.0, rect.center().y),
                Align2::LEFT_CENTER,
                &entry.name,
                FontId::proportional(12.0),
                if entry.is_dir || is_selected {
                    TEXT
                } else {
                    MUTED
                },
            );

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
                    *clicked = Some(entry.path.clone());
                }
            }
            if open {
                self.dir_rows(ui, &entry.path, depth + 1, selected, clicked);
            }
        }
    }
}

/// Flechita de carpeta (▸ cerrada, ▾ abierta), dibujada con trazos.
fn chevron(ui: &Ui, c: Pos2, open: bool) {
    let stroke = Stroke::new(1.2, MUTED);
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
    ui.painter().line_segment([a, b], stroke);
    ui.painter().line_segment([b, d], stroke);
}
