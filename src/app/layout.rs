//! Cómo se reparten las zonas del centro y la barra de herramientas.

use super::*;

impl App {
    /// La barrita flotante del modo chat, que se mueve dentro de `area`.
    pub(super) fn toolbar(&mut self, ctx: &egui::Context, area: Rect) {
        if !self.chatting() {
            return;
        }
        use chat_view::toolbar::{State, Tool};
        let open = self.sidebar.open;
        let state = State {
            files: open && self.sidebar.tab == Tab::Files,
            changes: open && self.sidebar.tab == Tab::Git,
            terminal: self.terminals.open,
        };
        match self.chat_toolbar.show(ctx, area, self.chat_home, state) {
            // Un solo panel lateral: otro clic lo cierra.
            Some(tool @ (Tool::Files | Tool::Changes)) => {
                let (tab, on) = if tool == Tool::Files {
                    (Tab::Files, state.files)
                } else {
                    (Tab::Git, state.changes)
                };
                self.sidebar.tab = tab;
                self.sidebar.open = !on;
            }
            Some(Tool::Terminal) => {
                let cwd = self.cwd();
                self.terminals.toggle(ctx, &cwd);
            }
            Some(Tool::Normal) => self.agent_mode = false,
            None => {}
        }
    }

    /// Los agentes a la izquierda y el editor a la derecha, cada uno en su tarjeta y con el reparto
    /// que se quiera.
    pub(super) fn split_center(&mut self, ui: &mut Ui, title: Option<&str>) {
        self.panes.beside_files();
        let width = ui.available_width();
        egui::Panel::right("editor-split")
            .resizable(true)
            .default_size(width / 2.0)
            .min_size(SPLIT_MIN)
            .max_size(width - SPLIT_MIN)
            .show_separator_line(false)
            .frame(gap(SPLIT_GAP, 0, 0, 0))
            .show(ui, |ui| {
                card(ui, SURFACE.get(), |ui| self.editor_area(ui, title));
            });
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ui, |ui| {
                card(ui, SURFACE.get(), |ui| {
                    let cwd = self.cwd();
                    self.panes.tabs(ui, false);
                    self.panes.grid(ui, &cwd, false);
                });
            });
    }

    /// El centro: los agentes en terminal, el editor o la bienvenida.
    pub(super) fn center(&mut self, ui: &mut Ui, title: Option<&str>, opened: bool) {
        // Con un agente y algo abierto, si cabe, se reparten el centro.
        if self.panes.any()
            && (!self.editor.is_empty() || title.is_some())
            && ui.available_width() >= 2.0 * SPLIT_MIN
        {
            self.split_center(ui, title);
            return;
        }
        if opened {
            self.panes.show_files();
        }
        card(ui, SURFACE.get(), |ui| {
            let files = self.editor.has_tab() || title.is_some();
            if self.panes.any() {
                self.panes.tabs(ui, files);
            }
            if self.panes.showing() {
                let cwd = self.cwd();
                self.panes.grid(ui, &cwd, files);
                return;
            }
            if !self.panes.any() && self.editor.is_empty() && title.is_none() {
                if let Some(event) = self.welcome.show(ui, self.tree.root()) {
                    self.welcome_event(ui.ctx(), event);
                }
                return;
            }
            self.editor_area(ui, title);
        });
    }

    pub(super) fn editor_area(&mut self, ui: &mut Ui, title: Option<&str>) {
        // Con el teclado en una terminal o en un agente, los atajos son suyos.
        let shortcuts = !self.terminals.has_focus(ui.ctx())
            && !self.panes.has_focus(ui.ctx())
            && !self.chat_panel.has_focus(ui.ctx());
        let shown = self.editor.ui(ui, self.tree.root(), title, shortcuts);
        if shown.extra_closed {
            self.tutti.cancel_form();
        } else if shown.extra_active
            && let Some(file) = self.tutti.form_ui(ui)
        {
            self.editor.open(file);
        } else if shown.graph_active {
            self.graph.show(ui, &mut self.git);
        } else if shown.news_active {
            news::show(ui, self.news_since.as_deref());
        } else if shown.automations_active
            && let Some(project) = self.chat_project()
        {
            self.automations.show(ui, &project);
            self.automation_events();
        }
    }
}
