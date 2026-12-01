use eframe::egui::{self, Frame, ViewportCommand};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

use crate::theme::{BAR, SURFACE};
use crate::widgets::file_editor::FileEditor;
use crate::widgets::file_tree::FileTree;
use crate::widgets::titlebar::{self, Action};

#[derive(Default)]
pub struct App {
    tree: FileTree,
    editor: FileEditor,
}

impl App {
    /// Si hay cambios sin guardar, pregunta qué hacer. Devuelve `false` si se cancela.
    fn confirm_discard(&mut self) -> bool {
        if !self.editor.dirty() {
            return true;
        }
        let name = self
            .editor
            .path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Cambios sin guardar")
            .set_description(format!("¿Guardar los cambios de «{name}»?"))
            .set_buttons(MessageButtons::YesNoCancel)
            .show();
        match answer {
            MessageDialogResult::Yes => {
                self.editor.save();
                !self.editor.dirty() // si no se pudo guardar, no se sigue
            }
            MessageDialogResult::No => true,
            _ => false,
        }
    }

    fn open_folder(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.editor.clear();
            self.tree.set_root(dir);
        }
    }

    fn open_file(&mut self, file: std::path::PathBuf) {
        if self.editor.path() == Some(file.as_path()) || !self.confirm_discard() {
            return;
        }
        self.editor.open(file);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Cerrar la ventana con cambios sin guardar: se pregunta antes.
        if ui.input(|i| i.viewport().close_requested()) && !self.confirm_discard() {
            ui.send_viewport_cmd(ViewportCommand::CancelClose);
        }

        let project = self
            .tree
            .root()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        if let Some(Action::OpenFolder) = titlebar::show(ui, project.as_deref()) {
            self.open_folder();
        }

        let mut opened = None;
        if self.tree.root().is_some() {
            egui::Panel::left("file-tree")
                .resizable(true)
                .default_size(260.0)
                .min_size(160.0)
                .frame(Frame::NONE.fill(BAR))
                .show(ui, |ui| opened = self.tree.ui(ui, self.editor.path()));
        }
        if let Some(file) = opened {
            self.open_file(file);
        }
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(SURFACE))
            .show(ui, |ui| self.editor.ui(ui, self.tree.root()));
    }
}
