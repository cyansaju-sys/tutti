//! El proyecto abierto: carpeta, explorador, archivos, problemas y bienvenida.

use super::*;

impl App {
    /// Al cambiar de proyecto reabre sus archivos; mientras, guarda los que haya abiertos.
    pub(super) fn sync_session(&mut self, ctx: &egui::Context) {
        // Las pruebas no tocan los ajustes del usuario.
        if cfg!(test) {
            return;
        }
        let Some(root) = self.tree.root() else {
            self.session = None;
            return;
        };
        match &mut self.session {
            Some((project, last)) if project == root => {
                let now = self.editor.session();
                if *last != now {
                    session::save(root, &now);
                    *last = now;
                }
                // Las terminales, cada poco: así se conservan aunque la app se cierre de golpe.
                const EVERY: std::time::Duration = std::time::Duration::from_secs(3);
                match EVERY.checked_sub(self.terminals_saved.0.elapsed()) {
                    None => self.save_terminals(),
                    // Lo último que salió queda guardado aunque ya no se dibuje nada más.
                    Some(left) => ctx.request_repaint_after(left),
                }
            }
            _ => {
                let saved = session::load(root);
                // Lo abierto por la línea de órdenes se queda delante.
                let asked = self.editor.session().active;
                self.editor.restore(&saved);
                if let Some(file) = asked {
                    self.editor.open(file);
                }
                self.session = Some((root.to_path_buf(), self.editor.session()));
                let kept = scrollback::load(root);
                self.terminals_saved = (std::time::Instant::now(), kept.clone());
                self.terminals.restore(ctx, root, kept);
            }
        }
    }

    /// Guarda las terminales del proyecto abierto, si cambiaron.
    pub(super) fn save_terminals(&mut self) {
        let Some((project, _)) = &self.session else {
            return;
        };
        // Recién cambiado de proyecto, lo que hay en pantalla todavía no es suyo.
        if self.tree.root() != Some(project) {
            return;
        }
        let now = self.terminals.snapshot();
        if self.terminals_saved.1 != now {
            scrollback::save(project, &now);
        }
        self.terminals_saved = (std::time::Instant::now(), now);
    }

    /// Carpeta de trabajo de las terminales: el proyecto abierto o, si no hay, la carpeta personal.
    pub(super) fn cwd(&self) -> std::path::PathBuf {
        self.tree
            .root()
            .map(std::path::Path::to_path_buf)
            .or_else(|| Some(crate::functions::mcp::home()).filter(|h| h.is_dir()))
            .unwrap_or_else(|| std::path::PathBuf::from("/"))
    }

    /// Junta los problemas: los de los servidores de lenguaje y los conflictos que marca git.
    pub(super) fn refresh_problems(&mut self, ctx: &egui::Context) {
        let wake: Wake = {
            let ctx = ctx.clone();
            std::sync::Arc::new(move || ctx.request_repaint())
        };
        let saved = self.editor.take_saved();
        self.lsp
            .sync(self.tree.root(), self.editor.texts(), &saved, &wake);
        if !saved.is_empty() {
            self.git.invalidate();
        }

        let conflicts: Vec<std::path::PathBuf> = self
            .git
            .status()
            .map(|s| {
                s.files
                    .iter()
                    .filter(|f| f.code == 'C')
                    .map(|f| s.top.join(&f.path))
                    .collect()
            })
            .unwrap_or_default();
        self.problems = problems::find(&conflicts, self.editor.texts());
        self.problems.extend(self.lsp.problems());
        let warnings = self.problems.iter().filter(|p| p.warning).count();
        self.footer.problems = (self.problems.len() - warnings, warnings);
        self.editor.set_problems(&self.problems);
    }

    /// El árbol de archivos y, fijos abajo, los roles del proyecto.
    pub(super) fn explorer(&mut self, ui: &mut egui::Ui) {
        let Some(project) = self.tree.root().map(std::path::Path::to_path_buf) else {
            self.tree.ui(ui, TreeAction::ALL);
            return;
        };
        // En «Modo agentes» los roles están en «Personalización».
        if self.chatting() {
            self.tree.ui(ui, TreeAction::ALL);
            return;
        }
        let area = ui.available_rect_before_wrap();
        // Con el árbol plegado, los roles suben bajo su cabecera y usan el resto, como en git.
        let height = match self.tree.folded_height() {
            Some(header) => area.height() - header,
            None => self.agents.roles_height(area.height()).min(area.height()),
        };
        let (top, bottom) = area.split_top_bottom_at_y(area.bottom() - height);
        let part = |ui: &mut egui::Ui, rect: egui::Rect| {
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            child
        };
        self.tree.ui(&mut part(ui, top), TreeAction::ALL);
        let can_run = self.hub.is_some();
        self.agents
            .roles_section(&mut part(ui, bottom), &project, can_run);
        let folded = self.tree.folded_height().is_some();
        self.agents.roles_divider(ui, area, bottom.top(), folded);
    }

    pub(super) fn tree_events(&mut self, ctx: &egui::Context) {
        for event in self.tree.take_events() {
            match event {
                TreeEvent::OpenFile(file) => self.open_file(file),
                TreeEvent::FocusEditor => self.editor.focus_active(),
                TreeEvent::OpenFolder => self.after_discard(ctx, Pending::OpenFolder),
                TreeEvent::Renamed { from, to } => self.editor.rename_paths(&from, &to),
                TreeEvent::Removed(path) => self.editor.drop_paths(&path),
                TreeEvent::Changed => self.git.invalidate(),
                TreeEvent::SendToAgent(paths) => self.send_files(&paths),
                TreeEvent::History(path) => self.git.file_history(ctx, path),
                TreeEvent::Error(text) => self.footer.notify(true, text),
            }
        }
    }

    /// Lo abierto en las terminales es del proyecto que se deja: se cierra y se termina.
    pub(super) fn leave_project(&mut self) {
        self.save_terminals();
        self.terminals.close_all();
        self.panes.close_all();
    }

    pub(super) fn set_project(&mut self, dir: std::path::PathBuf) {
        if self.tree.root() != Some(dir.as_path()) {
            self.leave_project();
            self.splash = Some(Splash::new(&dir, false));
        }
        self.editor.clear();
        crate::functions::system::storage::remember_project(&dir);
        self.tree.set_root(dir);
        self.graph = Graph::default();
        self.picker = None;
    }

    pub(super) fn open_file(&mut self, file: std::path::PathBuf) {
        if let Some(root) = self.tree.root() {
            quick_open::remember(root, &file);
        }
        self.editor.open(file); // cada pestaña conserva sus cambios: no hace falta preguntar
    }

    pub(super) fn welcome_event(&mut self, ctx: &egui::Context, event: welcome::Event) {
        match event {
            welcome::Event::OpenFolder => self.title_action(ctx, Action::OpenFolder),
            welcome::Event::OpenFile => self.title_action(ctx, Action::OpenFile),
            welcome::Event::ChatMode => self.title_action(ctx, Action::AgentMode),
            welcome::Event::OpenProject(dir) => self.title_action(ctx, Action::OpenRecent(dir)),
            welcome::Event::OpenAgent(agent) if self.tree.root().is_some() => {
                let cwd = self.cwd();
                self.panes.open(ctx, &cwd, &agent);
            }
            welcome::Event::OpenAgent(_) => {
                self.footer
                    .notify(true, t("store.openProjectFirst").to_owned());
            }
            welcome::Event::News => self.open_news(None),
            welcome::Event::MoreAgents => {
                self.sidebar.tab = Tab::Agents;
                self.sidebar.open = true;
            }
        }
    }

    /// Abre la pestaña de novedades; `since` es la versión desde la que se actualizó.
    pub(super) fn open_news(&mut self, since: Option<String>) {
        self.news_since = since;
        self.editor.open_news();
    }
}
