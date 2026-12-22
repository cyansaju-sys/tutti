//! El chat, el Copilot y el envío de archivos o texto al agente.

use super::*;

impl App {
    /// El chat solo se ve en «Modo agentes» y con un proyecto abierto.
    pub(super) fn chatting(&self) -> bool {
        self.chat_project().is_some()
    }

    pub(super) fn chat_project(&self) -> Option<std::path::PathBuf> {
        let root = self.tree.root().filter(|_| self.agent_mode)?;
        Some(root.to_path_buf())
    }

    /// Atiende lo que llega del agente y lo que se pide desde sus paneles.
    pub(super) fn chat_step(&mut self, ctx: &egui::Context) {
        let wake: Wake = {
            let ctx = ctx.clone();
            std::sync::Arc::new(move || ctx.request_repaint())
        };
        self.chat.sync(self.tree.root(), &wake);
        if self.chat.take_touched() {
            self.editor.reload_clean();
            self.git.invalidate();
        }
        for event in self.chat_panel.take_events() {
            match event {
                chat_view::Event::OpenFile(file) => {
                    let file = self.cwd().join(file);
                    self.open_file(file);
                }
                chat_view::Event::Resume { session, title } => {
                    self.resume(ctx, &session, &title);
                }
                chat_view::Event::Error(text) => self.footer.notify(true, text),
                chat_view::Event::Customize(item) => self.customize = Some(item),
                chat_view::Event::Automations => self.editor.open_automations(),
            }
        }
    }

    /// Al entrar en «Modo agentes» la barra lateral se abre en Archivos; al salir, vuelve como estaba.
    pub(super) fn agent_sidebar(&mut self) {
        if self.agent_mode {
            if self.before_agents.is_none() {
                self.before_agents = Some((self.sidebar.tab, self.sidebar.open));
                self.sidebar.tab = Tab::Files;
                self.sidebar.open = true;
            }
        } else if let Some((tab, open)) = self.before_agents.take() {
            self.sidebar.tab = tab;
            self.sidebar.open = open;
        }
    }

    /// El diálogo «Personalizaciones del agente».
    pub(super) fn customize_dialog(&mut self, ctx: &egui::Context) {
        let Some(project) = self.chat_project() else {
            self.customize = None;
            return;
        };
        let Some(mut item) = self.customize else {
            return;
        };
        let panels = chat_view::customize::Panels {
            tutti: &mut self.tutti,
            powers: &mut self.powers,
            agents: &mut self.agents,
            can_run: self.hub.is_some(),
        };
        let shown = chat_view::customize::show(ctx, &mut item, &project, panels);
        self.customize = (!shown.close).then_some(item);
        if let Some(file) = shown.open {
            self.open_file(file);
        }
    }

    /// Atiende lo que pidió la vista de automatizaciones.
    pub(super) fn automation_events(&mut self) {
        use crate::widgets::features::automations::Event;
        for event in self.automations.take_events() {
            match event {
                // Lanzarla a mano lleva al chat, donde corre: la pestaña de automatizaciones se cierra.
                Event::Run(auto) => {
                    self.editor.close_automations();
                    self.run_automation(&auto.agent, &auto.prompt, &auto.name);
                }
                Event::AskAgent(agent, text) => {
                    self.editor.close_automations();
                    self.run_automation(&agent, &text, "");
                }
                Event::Notice(error, text) => self.footer.notify(error, text),
            }
        }
    }

    /// Abre una sesión nueva con ese agente y le da la tarea. Con `name`, avisa de que arrancó.
    fn run_automation(&mut self, agent: &str, text: &str, name: &str) {
        let agent = crate::functions::chat::conversation::AGENTS
            .into_iter()
            .find(|a| a.command() == agent)
            .unwrap_or_default();
        self.chat.new_session(agent);
        self.chat.send(text);
        if !name.is_empty() {
            self.footer
                .notify(false, crate::i18n::tv("auto.ran", &[("name", name)]));
        }
    }

    /// Cada medio minuto mira si a alguna automatización activa del proyecto le toca ya.
    pub(super) fn automation_tick(&mut self, ctx: &egui::Context) {
        const EVERY: std::time::Duration = std::time::Duration::from_secs(30);
        ctx.request_repaint_after(EVERY);
        if self
            .automation_checked
            .is_some_and(|at| at.elapsed() < EVERY)
        {
            return;
        }
        self.automation_checked = Some(std::time::Instant::now());
        let Some(project) = self.chat_project() else {
            return;
        };
        let now = crate::functions::automation::now();
        for auto in crate::functions::automation::due(&project, now) {
            crate::functions::automation::mark_run(&project, &auto.id, now);
            self.run_automation(&auto.agent, &auto.prompt, &auto.name);
        }
    }

    /// La tarjeta del chat.
    pub(super) fn chat_card(&mut self, ui: &mut Ui, project: &std::path::Path) {
        let area = ui.max_rect();
        let branch = self.git.status().map(|s| s.branch.clone());
        let place = chat_view::Place {
            project,
            branch: branch.as_deref(),
            compact: !self.sessions_shown,
            file: self.editor.active_file(),
            selected: self.editor.selected_lines(),
        };
        card(ui, SURFACE.get(), |ui| {
            self.chat_panel.show(ui, &mut self.chat, &place);
        });
        self.chat_home = area;
    }

    /// El chat a la izquierda del resto del centro, si hay algo que poner al lado.
    pub(super) fn chat_column(&mut self, ui: &mut Ui, project: &std::path::Path, alone: bool) {
        if alone {
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(ui, |ui| {
                    self.chat_card(ui, project);
                });
            return;
        }
        let width = ui.available_width();
        egui::Panel::left("chat-column")
            .resizable(true)
            .default_size(width / 2.0)
            .min_size(SPLIT_MIN.min(width / 2.0))
            .max_size((width - SPLIT_MIN).max(width / 2.0))
            .show_separator_line(false)
            .frame(gap(0, SPLIT_GAP, 0, 0))
            .show(ui, |ui| self.chat_card(ui, project));
    }

    /// Lleva a Copilot lo que se escribe y al editor lo que propone; y su diálogo.
    pub(super) fn copilot_step(&mut self, ctx: &egui::Context) {
        let wake: Wake = {
            let ctx = ctx.clone();
            std::sync::Arc::new(move || ctx.request_repaint())
        };
        match self.editor.take_suggestion_answer() {
            Some(GhostAnswer::Accepted) => self.copilot.accepted(),
            Some(GhostAnswer::Dismissed) => self.copilot.dismiss(),
            None => {}
        }
        self.copilot.sync(self.tree.root(), &wake);
        if self.copilot.enabled() {
            let now = std::time::Instant::now();
            if let Some(wait) = self.copilot.observe(self.editor.caret(), now) {
                ctx.request_repaint_after(wait);
            }
        }
        if self.editor.suggestion_visible() {
            self.copilot.shown();
        }
        if self.editor.set_suggestion(self.copilot.suggestion()) {
            ctx.request_repaint(); // acaba de llegar o de irse
        }
        if let Some(text) = self.copilot.take_notice() {
            self.footer.notify(false, text);
        }
        self.copilot_dialog |= self.settings.take_copilot();
        if self.copilot_dialog && copilot_view::show(ctx, &mut self.copilot) {
            self.copilot_dialog = false;
        }
    }

    /// Abre en un panel de agente una sesión del historial, en la carpeta donde se hizo.
    pub(super) fn resume(&mut self, ctx: &egui::Context, session: &AgentSession, title: &str) {
        if self.chatting() {
            let agent = match session.command.as_str() {
                "codex" => Agent::Codex,
                "opencode" => Agent::OpenCode,
                _ => Agent::Claude,
            };
            self.chat.resume(agent, &session.id, &session.file);
            return;
        }
        let found = crate::functions::ai::agents::detect()
            .into_iter()
            .find(|a| a.command == session.command);
        let Some(mut agent) = found else {
            self.footer.notify(true, t("us.cannotResume").to_owned());
            return;
        };
        agent.args.extend(session.resume_args());
        agent.name = format!("{} · {title}", agent.name);
        let cwd = if session.cwd.is_dir() {
            session.cwd.clone()
        } else {
            self.cwd()
        };
        self.panes.open(ctx, &cwd, &agent);
    }

    /// El agente que recibe lo que se manda: el del chat en modo agente; si no, el de la terminal
    /// activa.
    fn active_agent(&self) -> Option<String> {
        if self.chatting() {
            Some(self.chat.conversation.agent.command().to_owned())
        } else {
            self.panes.current_command().map(str::to_owned)
        }
    }

    /// Manda `text` al agente activo: al chat en modo agente, o a la terminal que esté delante. Con
    /// `submit` lo envía; si no, solo lo deja escrito. Devuelve `false` si no hay a quién dárselo.
    pub(super) fn deliver(&mut self, text: &str, submit: bool) -> bool {
        if self.chatting() {
            if submit {
                self.chat.send(text);
            } else {
                self.chat_panel.insert(&self.chat, text);
            }
            return true;
        }
        self.panes.type_into_current(text, submit)
    }

    /// Como `deliver`, pero avisa en el pie si no había agente.
    fn deliver_or_warn(&mut self, text: Option<String>) {
        if !text.is_some_and(|text| self.deliver(&text, false)) {
            self.footer.notify(true, t("fs.noAgent").to_owned());
        }
    }

    /// Escribe en el agente activo las referencias a esos archivos.
    pub(super) fn send_files(&mut self, paths: &[std::path::PathBuf]) {
        let root = self.cwd();
        let text = self.active_agent().map(|command| {
            let refs: Vec<String> = paths
                .iter()
                .map(|p| agent_ref::reference(&command, &root, p))
                .collect();
            refs.join(" ") + " "
        });
        self.deliver_or_warn(text);
    }

    /// Ctrl+L: la selección (o la línea del cursor) al agente activo.
    pub(super) fn send_selection(&mut self) {
        let Some((path, lines, code)) = self.editor.selection() else {
            return;
        };
        let root = self.cwd();
        let text = self
            .active_agent()
            .map(|command| agent_ref::selection(&command, &root, &path, lines, &code));
        self.deliver_or_warn(text);
    }

    /// El diálogo de «Abrir un agente».
    pub(super) fn pick_agent(&mut self, ctx: &egui::Context) {
        let Some(picker) = &mut self.agent_picker else {
            return;
        };
        match picker.show(ctx) {
            agent_picker::Outcome::Open => {}
            agent_picker::Outcome::Closed => self.agent_picker = None,
            agent_picker::Outcome::Chosen(agent) => {
                self.agent_picker = None;
                let cwd = self.cwd();
                self.panes.open(ctx, &cwd, &agent);
            }
        }
    }
}
