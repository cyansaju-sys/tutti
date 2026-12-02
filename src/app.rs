use eframe::egui::{
    self, Color32, Frame, Margin, Rect, Stroke, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

use crate::ui::theme::{BG, LINE, MUTED, PANEL, SURFACE, TERMINAL};
use crate::widgets::file_editor::FileEditor;
use crate::widgets::file_tree::{Action as TreeAction, FileTree, TreeEvent};
use crate::widgets::footer::{self, Footer};
use crate::widgets::resize;
use crate::widgets::sidebar::{Sidebar, Tab};
use crate::widgets::terminal::Terminals;
use crate::widgets::titlebar::{self, Action};
use crate::widgets::tutti::TuttiView;

/// Una zona de la ventana como «tarjeta»: fondo propio, borde fino y esquinas redondeadas (`rounded-lg border border-line`).
fn card(ui: &mut Ui, fill: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(8.0)
        .inner_margin(Margin::same(1))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            add(ui);
        });
}

/// Marco transparente de un panel: deja el hueco entre tarjetas (el color de la ventana).
fn gap(left: i8, right: i8, top: i8, bottom: i8) -> Frame {
    Frame::NONE.fill(BG).inner_margin(Margin {
        left,
        right,
        top,
        bottom,
    })
}

pub struct App {
    tree: FileTree,
    /// Sección Tutti: acordeón con lo que hay en la carpeta `.tutti` del proyecto.
    tutti: TuttiView,
    editor: FileEditor,
    sidebar: Sidebar,
    terminals: Terminals,
    footer: Footer,
    /// El formulario de Tutti estaba abierto en el fotograma anterior.
    form_tab: bool,
}

impl Default for App {
    fn default() -> Self {
        let mut tree = FileTree::default();
        // Se abre el proyecto que se dejó abierto la última vez.
        if let Some(project) = crate::functions::storage::last_project() {
            tree.set_root(project);
        }
        Self {
            tree,
            tutti: TuttiView::default(),
            editor: FileEditor::default(),
            sidebar: Sidebar::default(),
            terminals: Terminals::default(),
            footer: Footer::default(),
            form_tab: false,
        }
    }
}

impl App {
    /// Si hay cambios sin guardar, pregunta qué hacer. Devuelve `false` si se cancela.
    fn confirm_discard(&mut self) -> bool {
        let names = self.editor.dirty_names();
        if names.is_empty() {
            return true;
        }
        let what = if names.len() == 1 {
            format!("«{}»", names[0])
        } else {
            format!("{} archivos", names.len())
        };
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Cambios sin guardar")
            .set_description(format!("¿Guardar los cambios de {what}?"))
            .set_buttons(MessageButtons::YesNoCancel)
            .show();
        match answer {
            MessageDialogResult::Yes => {
                self.editor.save_all();
                !self.editor.dirty() // si no se pudo guardar, no se sigue
            }
            MessageDialogResult::No => true,
            _ => false,
        }
    }

    /// Carpeta de trabajo de las terminales: el proyecto abierto o, si no hay, la carpeta personal.
    fn cwd(&self) -> std::path::PathBuf {
        self.tree
            .root()
            .map(std::path::Path::to_path_buf)
            .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from))
            .unwrap_or_else(|| std::path::PathBuf::from("/"))
    }

    fn open_folder(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.editor.clear();
            crate::functions::storage::remember_project(&dir);
            self.tree.set_root(dir);
        }
    }

    fn open_file(&mut self, file: std::path::PathBuf) {
        self.editor.open(file); // cada pestaña conserva sus cambios: no hace falta preguntar
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Con la recarga en caliente, cada fotograma pasa por el código más reciente.
        #[cfg(feature = "hot")]
        dioxus_devtools::subsecond::call(|| self.draw(ui));
        #[cfg(not(feature = "hot"))]
        self.draw(ui);
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui) {
        // Cerrar la ventana con cambios sin guardar: se pregunta antes.
        if ui.input(|i| i.viewport().close_requested()) && !self.confirm_discard() {
            ui.send_viewport_cmd(ViewportCommand::CancelClose);
        }

        let project = self
            .tree
            .root()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        match titlebar::show(ui, project.as_deref(), self.terminals.open) {
            Some(Action::OpenFolder) => self.open_folder(),
            Some(Action::NewTerminal) => {
                let cwd = self.cwd();
                self.terminals.add(ui.ctx(), &cwd);
            }
            Some(Action::ToggleTerminal) => {
                let cwd = self.cwd();
                self.terminals.toggle(ui.ctx(), &cwd);
            }
            None => {}
        }

        // El pie va primero para ocupar todo el ancho, por debajo de las demás zonas.
        egui::Panel::bottom("footer")
            .exact_size(footer::HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(PANEL))
            .show(ui, |ui| self.footer.ui(ui, self.tree.root()));

        // Barra lateral: iconos + sección, juntos en una tarjeta.
        let mut tree_event = None;
        let width = Sidebar::bar_width() + if self.sidebar.open { 260.0 } else { 0.0 } + 9.0;
        egui::Panel::left("sidebar")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(gap(4, 3, 1, 4))
            .show(ui, |ui| {
                card(ui, PANEL, |ui| {
                    let rect = ui.max_rect();
                    let bar =
                        Rect::from_min_size(rect.min, vec2(Sidebar::bar_width(), rect.height()));
                    ui.scope_builder(UiBuilder::new().max_rect(bar), |ui| self.sidebar.bar(ui));
                    if self.sidebar.open {
                        let section = Rect::from_min_max(pos2(bar.right(), rect.top()), rect.max);
                        ui.scope_builder(UiBuilder::new().max_rect(section), |ui| {
                            let tab = self.sidebar.tab;
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add_space(14.0);
                                ui.label(
                                    egui::RichText::new(tab.title())
                                        .size(12.0)
                                        .color(MUTED.gamma_multiply(0.75)),
                                );
                            });
                            // Por ahora solo el explorador tiene contenido; el resto de secciones están vacías.
                            let selected = self.editor.path();
                            if tab == Tab::Files && self.tree.root().is_some() {
                                tree_event = self.tree.ui(ui, selected, TreeAction::ALL);
                            } else if tab == Tab::Tutti {
                                self.tutti.set_project(self.tree.root());
                                if let Some(file) = self.tutti.ui(ui) {
                                    tree_event = Some(TreeEvent::OpenFile(file));
                                }
                            }
                        });
                    }
                });
            });
        match tree_event {
            Some(TreeEvent::OpenFile(file)) => self.open_file(file),
            Some(TreeEvent::OpenFolder) => self.open_folder(),
            None => {}
        }

        if self.terminals.open {
            let cwd = self.cwd();
            let height = ui.available_height();
            // Maximizado usa otro id: así el tamaño que tenía el panel se conserva al restaurarlo.
            let panel = if self.terminals.maximized {
                egui::Panel::bottom("terminal-max")
                    .resizable(false)
                    .exact_size((height - 40.0).max(90.0))
            } else {
                egui::Panel::bottom("terminal")
                    .resizable(true)
                    .default_size(260.0)
                    .min_size(90.0)
                    .max_size((height - 120.0).max(90.0))
            };
            panel
                .show_separator_line(false)
                .frame(gap(3, 4, 2, 4))
                .show(ui, |ui| {
                    card(ui, TERMINAL, |ui| self.terminals.ui(ui, &cwd));
                });
        }
        let bottom = if self.terminals.open { 2 } else { 4 };
        egui::CentralPanel::default()
            .frame(gap(3, 4, 1, bottom))
            .show(ui, |ui| {
                card(ui, SURFACE, |ui| {
                    // El formulario de creación de Tutti es una pestaña más del editor.
                    let title = self.tutti.form_title();
                    if title.is_some() && !self.form_tab {
                        self.editor.show_extra(); // acaba de abrirse: se pone delante
                    }
                    self.form_tab = title.is_some();
                    let shown = self.editor.ui(ui, self.tree.root(), title);
                    if shown.extra_closed {
                        self.tutti.cancel_form();
                    } else if shown.extra_active
                        && let Some(file) = self.tutti.form_ui(ui)
                    {
                        self.editor.open(file);
                    }
                });
            });
        resize::handles(ui);
    }
}
