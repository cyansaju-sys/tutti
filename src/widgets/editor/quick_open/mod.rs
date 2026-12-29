//! «Abrir archivo…»: un buscador de los archivos del proyecto, como el de la app anterior. Con la
//! caja vacía enseña los abiertos hace poco; escribiendo, busca en todos (coincidencia difusa).

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, FontId, Image, Rect, Ui, pos2, vec2};

use crate::functions::{editor::files, system::storage};
use crate::i18n::t;
use crate::ui::icons;
use crate::ui::search_dialog::{self, Keys};
use crate::ui::theme::{MUTED, TEXT};

const SHOWN: usize = 200;
const REMEMBERED: usize = 15;

fn key(root: &Path) -> String {
    format!("tutti.recentFiles.{}", root.display())
}

fn recent(root: &Path) -> Vec<String> {
    storage::get(&key(root))
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Apunta un archivo abierto como el más reciente del proyecto.
pub fn remember(root: &Path, file: &Path) {
    let Ok(relative) = file.strip_prefix(root) else {
        return;
    };
    let relative = relative.display().to_string();
    let mut list = recent(root);
    list.retain(|p| *p != relative);
    list.insert(0, relative);
    list.truncate(REMEMBERED);
    if let Ok(text) = serde_json::to_string(&list) {
        storage::set(&key(root), &text);
    }
}

/// Olvida los archivos abiertos hace poco del proyecto.
pub fn forget(root: &Path) {
    storage::set(&key(root), "[]");
}

/// «clk» encuentra «Claude»: las letras, en orden, aunque haya otras en medio.
fn matches(text: &str, query: &str) -> bool {
    let mut letters = text.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .flat_map(char::to_lowercase)
        .all(|c| letters.any(|l| l == c))
}

pub struct QuickOpen {
    root: PathBuf,
    /// Rutas relativas al proyecto.
    files: Vec<String>,
    recent: Vec<String>,
    query: String,
    index: usize,
}

impl QuickOpen {
    pub fn new(root: &Path) -> Self {
        let files = files::project_files(root);
        let mut recent = recent(root);
        recent.retain(|p| files.contains(p));
        Self {
            root: root.to_path_buf(),
            files,
            recent,
            query: String::new(),
            index: 0,
        }
    }

    fn found(&self) -> Vec<&String> {
        if self.query.is_empty() {
            return self.recent.iter().collect();
        }
        self.files
            .iter()
            .filter(|f| matches(f, &self.query))
            .take(SHOWN)
            .collect()
    }

    /// Dibuja el diálogo. `Some` cuando hay que cerrarlo, con el archivo elegido si lo hay.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Option<PathBuf>> {
        let keys = Keys::take(ctx);
        let mut query = std::mem::take(&mut self.query);
        // Sin buscar, la lista son los recientes: se pueden limpiar desde el buscador.
        let clearable = self.query.is_empty() && !self.recent.is_empty();
        let (chosen, closed, clear) = search_dialog::show_with_action(
            ctx,
            "quick-open",
            "Abrir archivo…",
            &mut query,
            clearable.then(|| t("dlg.quickOpenClear")),
            |ui, query, field| {
                field.request_focus();
                self.query.clone_from(query);
                if field.changed() {
                    self.index = 0;
                }
                self.list(ui, keys)
            },
        );
        if clear {
            forget(&self.root);
            self.recent.clear();
            self.index = 0;
        }
        self.query = query;
        match chosen {
            Some(file) => Some(Some(self.root.join(file))),
            None => closed.then_some(None),
        }
    }

    fn list(&mut self, ui: &mut Ui, keys: Keys) -> Option<String> {
        let count = self.found().len();
        self.index = keys.step(self.index.min(count.saturating_sub(1)), count);
        let index = self.index;
        let mut hovered = None;
        let found = self.found();
        if found.is_empty() {
            let text = if self.query.is_empty() {
                "Aún no has abierto archivos: escribe para buscar"
            } else {
                "Ningún archivo coincide"
            };
            ui.add_space(6.0);
            ui.label(egui::RichText::new(text).size(12.0).color(MUTED.get()));
            ui.add_space(6.0);
            return None;
        }
        let mut chosen = keys.enter.then(|| found[index].clone());
        search_dialog::list(ui, |ui| {
            for (i, file) in found.iter().enumerate() {
                let (rect, response) = search_dialog::slim_row(ui, Some(i == index));
                if i == index && keys.moved() {
                    response.scroll_to_me(None);
                }
                if response.hovered() && ui.input(|i| i.pointer.is_moving()) {
                    hovered = Some(i);
                }
                let (folder, name) = file.rsplit_once('/').unwrap_or(("", file));
                if let Some(source) = icons::source(name, false, false, false) {
                    let center = pos2(rect.left() + search_dialog::ICON_X, rect.center().y);
                    Image::new(source)
                        .paint_at(ui, Rect::from_center_size(center, vec2(14.0, 14.0)));
                }
                let painter = ui.painter_at(rect);
                let drawn = painter.text(
                    pos2(rect.left() + search_dialog::TEXT_X, rect.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(12.0),
                    TEXT.get(),
                );
                painter.text(
                    pos2(drawn.right() + 8.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    folder,
                    FontId::proportional(10.5),
                    MUTED.get(),
                );
                if response.clicked() {
                    chosen = Some((*file).clone());
                }
            }
        });
        // El ratón también mueve la selección: solo hay una fila marcada.
        if let Some(index) = hovered {
            self.index = index;
        }
        chosen
    }
}

#[cfg(test)]
#[path = "../../../../tests/widgets/editor/quick_open/mod.rs"]
mod tests;
