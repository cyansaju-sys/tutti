//! Lo que viene de git: refresco y eventos del panel.

use super::*;

impl App {
    /// Pone al día lo que depende de git: colores del explorador y marcas del editor.
    pub(super) fn refresh_git(&mut self, ctx: &egui::Context) {
        self.git.poll(ctx, self.tree.root());
        if self.git.generation() != self.git_seen {
            self.git_seen = self.git.generation();
            let status = self.git.status();
            let changes = status.map_or(0, |s| s.files.len());
            self.tree.set_git(
                status.map(git_view::colors).unwrap_or_default(),
                status.map(git_view::codes).unwrap_or_default(),
                status.map(|s| s.ignored.clone()).unwrap_or_default(),
            );
            // Aparecieron o desaparecieron archivos (desde la terminal, por ejemplo).
            if changes != self.git_changes {
                self.git_changes = changes;
                self.tree.reload();
            }
        }
        let info = self
            .editor
            .text_path()
            .map(std::path::Path::to_path_buf)
            .and_then(|path| self.git.file_info(ctx, &path));
        self.editor.set_git(info);
    }

    pub(super) fn git_events(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.editor.take_history_request() {
            self.git.file_history(ctx, path);
        }
        if let Some(request) = self.editor.take_log_request() {
            self.git.log_action(ctx, request);
        }
        if let Some(request) = self.editor.take_hunk() {
            self.git
                .hunk(ctx, request.source, request.index, request.action);
        }
        for event in self.git.take_events() {
            match event {
                Event::Notice { error, text } => self.footer.notify(error, text),
                Event::FilesChanged => {
                    self.editor.reload_clean();
                    self.tree.reload();
                }
                Event::OpenFile(file) => self.open_file(file),
                Event::OpenDiff {
                    path,
                    label,
                    before,
                    after,
                    source,
                } => self.editor.open_diff(path, label, &before, &after, source),
                Event::OpenProject(folder) => {
                    self.after_discard(ctx, Pending::OpenProject(folder));
                }
                Event::OpenAgentIn {
                    dir,
                    label,
                    mut agent,
                } => {
                    agent.name = format!("{} · {label}", agent.name);
                    self.panes.open(ctx, &dir, &agent);
                }
                Event::OpenFileLog { top, path, commits } => {
                    self.editor.open_file_log(top, path, commits);
                }
                Event::ShowBranches => self.picker = Picker::new(&self.git),
                Event::ShowCommits => self.editor.open_graph(),
                Event::ShowFiles => self.sidebar.tab = Tab::Files,
            }
        }
    }
}
