//! La ventana: barra de título, atajos, diálogos, actualizaciones y avisos de hilos.

use super::*;

impl App {
    /// Abre los agentes que pide el reparto de tareas y muestra sus avisos.
    pub(super) fn orchestra_events(&mut self, ctx: &egui::Context) {
        let Some(hub) = &self.hub else {
            return;
        };
        for request in hub.take_requests() {
            let opened =
                self.panes
                    .open_delegated(ctx, &request.cwd, &request.agent, &request.prompt);
            // Si quien lo pidió ya no espera, no hay a quién contestar.
            let _ = request.reply.send(opened);
        }
        for text in hub.take_notices() {
            self.footer.notify(false, text);
        }
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        for waiting in hub.take_attention() {
            // Si lo está viendo, no hace falta avisar.
            if focused && self.panes.is_current(&waiting.id) {
                continue;
            }
            let name = waiting.name.split(" · ").next().unwrap_or_default();
            self.footer
                .notify(false, tv("app.needsInput", &[("agent", name)]));
            if !focused {
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
        }
    }

    /// Vigila el proyecto abierto y hace lo que pidan sus hooks.
    pub(super) fn hook_events(&mut self) {
        let Some(hooks) = &self.hooks else {
            return;
        };
        hooks.watch(self.tree.root());
        for event in hooks.take() {
            match event {
                hook_run::Event::Notice { error, text } => {
                    self.editor.reload_clean();
                    self.footer.notify(error, text);
                }
                hook_run::Event::Agent { name, prompt } => {
                    let sent = self.panes.type_into_current(&prompt, true);
                    let key = if sent {
                        "m.hooks.sent"
                    } else {
                        "m.hooks.noAgent"
                    };
                    self.footer.notify(!sent, tv(key, &[("name", &name)]));
                }
            }
        }
    }

    /// Hace algo que perdería los cambios sin guardar; si los hay, antes pregunta.
    pub(super) fn after_discard(&mut self, ctx: &egui::Context, pending: Pending) {
        let names = self.editor.dirty_names();
        if names.is_empty() {
            return self.proceed(ctx, pending);
        }
        let what = if names.len() == 1 {
            format!("«{}»", names[0])
        } else {
            tv("pb.unsavedMany", &[("n", &names.len().to_string())])
        };
        let question = Confirm::new(tv("pb.unsavedAsk", &[("what", &what)]), t("us.save"))
            .title(t("pb.unsaved"))
            .alternative(t("pb.dontSave"));
        self.discarding = Some((question, pending));
        ctx.request_repaint();
    }

    pub(super) fn proceed(&mut self, ctx: &egui::Context, pending: Pending) {
        match pending {
            Pending::OpenFolder => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.set_project(dir);
                }
            }
            Pending::OpenProject(dir) => self.set_project(dir),
            Pending::PreviousProject => {
                if let Some(dir) = self.navigation.go_back(std::path::Path::is_dir) {
                    let splash = Splash::new(&dir, true);
                    self.set_project(dir);
                    self.splash = Some(splash);
                }
            }
            Pending::NextProject => {
                if let Some(dir) = self.navigation.go_forward(std::path::Path::is_dir) {
                    self.set_project(dir);
                }
            }
            Pending::CloseFolder => {
                self.leave_project();
                self.editor.clear();
                crate::functions::system::storage::forget_project();
                self.tree = FileTree::default();
                self.graph = Graph::default();
                self.picker = None;
                self.quick_open = None;
            }
            Pending::CloseWindow => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    pub(super) fn discard_dialog(&mut self, ctx: &egui::Context) {
        let Some((question, _)) = &mut self.discarding else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        let Some((_, pending)) = self.discarding.take() else {
            return;
        };
        match answer {
            Answer::Accept => {
                self.editor.save_all();
                // Si algo no se pudo guardar, no se sigue.
                if !self.editor.dirty() {
                    self.proceed(ctx, pending);
                }
            }
            Answer::Alternative => self.proceed(ctx, pending),
            Answer::Cancel => {}
        }
    }

    /// Lo que se pide desde la barra superior o con sus atajos.
    pub(super) fn title_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::NewWindow => {
                if let Err(e) = new_window() {
                    self.footer
                        .notify(true, tv("title.windowFailed", &[("error", &e.to_string())]));
                }
            }
            Action::Back => self.after_discard(ctx, Pending::PreviousProject),
            Action::Forward => self.after_discard(ctx, Pending::NextProject),
            Action::OpenFile => self.quick_open = self.tree.root().map(QuickOpen::new),
            Action::OpenFolder => self.after_discard(ctx, Pending::OpenFolder),
            Action::OpenRecent(dir) => self.after_discard(ctx, Pending::OpenProject(dir)),
            Action::Save => self.editor.save_active(),
            Action::SaveAll => self.editor.save_all(),
            Action::Revert => {
                self.panes.show_files(); // su pregunta la dibuja el editor
                self.editor.revert_active(ctx);
            }
            Action::CloseEditor => {
                self.panes.show_files();
                self.editor.close_active(ctx);
            }
            Action::CloseFolder => self.after_discard(ctx, Pending::CloseFolder),
            Action::NewTerminal => {
                let cwd = self.cwd();
                self.terminals.add(ctx, &cwd);
            }
            Action::OpenTerminal => {
                let cwd = self.cwd();
                self.terminals.toggle(ctx, &cwd);
            }
            Action::CloseTerminals => self.terminals.close_all(),
            Action::AgentMode if self.tree.root().is_none() => {
                self.footer
                    .notify(true, t("store.openProjectFirst").to_owned());
            }
            Action::Update => self.update_clicked(ctx),
            Action::AgentMode => {
                self.agent_mode = !self.agent_mode;
                crate::functions::system::prefs::set("editor_full", self.agent_mode);
            }
        }
    }

    pub(super) fn update_events(&mut self, ctx: &egui::Context) {
        if self.settings.take_check_updates() {
            let ctx = ctx.clone();
            let wake = std::sync::Arc::new(move || ctx.request_repaint());
            if self.updater.check_now(wake) {
                self.footer.notify(false, t("upd.checking").to_owned());
            }
        }
        let changed = self.updater.poll();
        if let Some(answer) = self.updater.take_answer() {
            let (error, text) = match answer {
                update::Answer::UpToDate => (
                    false,
                    tv(
                        "upd.upToDate",
                        &[("v", crate::functions::system::changelog::VERSION)],
                    ),
                ),
                update::Answer::Found(v) => (false, tv("app.updateAvailable", &[("v", &v)])),
                update::Answer::Failed => (true, t("upd.failed").to_owned()),
            };
            self.footer.notify(error, text);
        }
        if !changed {
            return;
        }
        match &self.updater.state {
            update::State::Error(message) => {
                let text = tv("app.updateFailed", &[("message", message)]);
                self.footer.notify(true, text);
            }
            // Se reinicia sola, salvo que se pierda algo.
            update::State::Ready => self.restart(ctx),
            _ => {}
        }
    }

    pub(super) fn update_clicked(&mut self, ctx: &egui::Context) {
        let wake: crate::functions::editor::lsp::Wake = {
            let ctx = ctx.clone();
            std::sync::Arc::new(move || ctx.request_repaint())
        };
        match &self.updater.state {
            update::State::Available(offer) if !self.updater.can_install() => {
                ctx.open_url(egui::OpenUrl::new_tab(offer.page.clone()));
            }
            update::State::Available(_) => self.updater.install(wake),
            update::State::Error(_) => self.updater.retry(wake),
            update::State::Ready => self.restart(ctx),
            update::State::Idle | update::State::Downloading(_) => {}
        }
    }

    /// Cierra y abre la versión recién instalada.
    pub(super) fn restart(&mut self, ctx: &egui::Context) {
        if self.editor.dirty() {
            self.footer
                .notify(false, t("app.updateSaveFirst").to_owned());
            return;
        }
        match self.updater.relaunch() {
            Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(e) => {
                let text = tv("app.updateFailed", &[("message", &e)]);
                self.footer.notify(true, text);
            }
        }
    }

    pub(super) fn go_line_dialog(&mut self, ctx: &egui::Context) {
        let Some(value) = &mut self.go_line else {
            return;
        };
        let file = self.editor.text_path().map(std::path::Path::to_path_buf);
        let mut go = false;
        let mut cancel = false;
        let closed = dialog::show(ctx, "go-line", 360.0, Some(t("dlg.goLine")), |ui| {
            let field = dialog::field(ui, value, t("dlg.lineNumber"));
            if !field.has_focus() && !field.lost_focus() {
                field.request_focus();
            }
            go |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if file.is_none() {
                dialog::text(ui, t("dlg.noTextFile"));
            }
            dialog::actions(ui, |ui| {
                go |= dialog::button(ui, t("dlg.go"), Kind::Primary, file.is_some()).clicked();
                cancel |= dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked();
            });
        });
        value.retain(|c| c.is_ascii_digit());
        let line = value.parse::<usize>().ok().filter(|&n| n > 0);
        if go && let (Some(line), Some(file)) = (line, file) {
            self.panes.show_files();
            self.editor.open_at(file, line, 0, 0);
            self.go_line = None;
        } else if closed || cancel {
            self.go_line = None;
        }
    }

    /// Los atajos del menú «Archivo». Con el teclado en la terminal son suyos (Ctrl+E, Ctrl+K…).
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        self.panes.shortcuts(ctx);
        if self.terminals.has_focus(ctx)
            || self.panes.has_focus(ctx)
            || ctx.memory(|m| m.top_modal_layer().is_some())
        {
            return;
        }
        let now = ctx.input(|i| i.time);
        let command = Modifiers::COMMAND;
        let press = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        let taken = |id: &str| keys::take(ctx, id);
        let replace = taken("replaceProject");
        if replace || taken("tab:search") {
            self.sidebar.tab = Tab::Search;
            self.sidebar.open = true;
            self.search.focus(replace);
            return;
        }
        if taken("toggleSidebar") {
            self.sidebar.open = !self.sidebar.open;
            return;
        }
        if taken("toggleTerminal") {
            return self.title_action(ctx, Action::OpenTerminal);
        }
        if taken("toggleEdit") {
            self.editor.read_only = !self.editor.read_only;
            let key = if self.editor.read_only {
                "title.readOnly"
            } else {
                "title.editing"
            };
            self.footer.notify(false, t(key).to_owned());
            return;
        }
        for (id, tab) in [
            ("tab:files", Tab::Files),
            ("tab:agents", Tab::Agents),
            ("tab:git", Tab::Git),
            ("tab:tutti", Tab::Tutti),
            ("tab:powers", Tab::Powers),
        ] {
            if taken(id) {
                self.sidebar.tab = tab;
                self.sidebar.open = true;
                return;
            }
        }
        if taken("openAgent") {
            if self.tree.root().is_some() {
                self.agent_picker = Some(agent_picker::Picker::new());
            } else {
                self.footer
                    .notify(true, t("store.openProjectFirst").to_owned());
            }
            return;
        }
        if press(command, Key::L) {
            return self.send_selection();
        }
        if taken("goLine") {
            self.go_line = Some(String::new());
            return;
        }
        let action = if taken("quickOpen") || taken("quickOpenAlt") {
            Some(Action::OpenFile)
        } else if press(command, Key::K) {
            self.chord = Some(now);
            None
        } else if self.chord.is_some_and(|t| now - t < 2.0) && press(command, Key::O) {
            self.chord = None;
            Some(Action::OpenFolder)
        } else if taken("quit") {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            None
        } else {
            None
        };
        if let Some(action) = action {
            self.title_action(ctx, action);
        }
    }
}
