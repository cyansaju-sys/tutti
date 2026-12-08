use eframe::egui::{
    self, Color32, CornerRadius, Frame, Key, Margin, Modifiers, Rect, Stroke, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};

use crate::functions::agent_ref;
use crate::functions::chat::{Agent, Chat};
use crate::functions::cli;
use crate::functions::copilot::Copilot;
use crate::functions::history::Session as AgentSession;
use crate::functions::lsp::{Lsp, Wake};
use crate::functions::navigation;
use crate::functions::orchestra::{Hub, View};
use crate::functions::problems::{self, Problem};
use crate::functions::session::{self, Session};
use crate::functions::tutti::hook_run;
use crate::functions::update::{self, Updater};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Answer, Confirm, Kind};
use crate::ui::keys;
use crate::ui::menu_key;
use crate::ui::theme;
use crate::ui::theme::{BG, PANEL, SURFACE, TERMINAL, TEXT};
use crate::widgets::agents::{self, AgentsPanel, picker as agent_picker};
use crate::widgets::chat::{self as chat_view, ChatPanel};
use crate::widgets::copilot as copilot_view;
use crate::widgets::file_editor::{FileEditor, GhostAnswer};
use crate::widgets::file_tree::{Action as TreeAction, FileTree, TreeEvent};
use crate::widgets::footer::{self, Footer};
use crate::widgets::git::graph::Graph;
use crate::widgets::git::picker::Picker;
use crate::widgets::git::{self as git_view, Event, Git};
use crate::widgets::news;
use crate::widgets::panes::Panes;
use crate::widgets::powers::PowersPanel;
use crate::widgets::quick_open::{self, QuickOpen};
use crate::widgets::resize;
use crate::widgets::search::{self, SearchPanel};
use crate::widgets::settings::Settings;
use crate::widgets::sidebar::{Sidebar, Tab};
use crate::widgets::splash::Splash;
use crate::widgets::terminal::Terminals;
use crate::widgets::titlebar::{self, Action};
use crate::widgets::tutti::TuttiView;
use crate::widgets::usage::{self as usage_view, UsagePanel};
use crate::widgets::welcome::{self, Welcome};

/// Una zona de la ventana como «tarjeta»: fondo propio, borde fino y esquinas redondeadas.
/// La columna de sesiones del «Modo agentes» y el ancho de ventana desde el que cabe.
const SESSIONS: f32 = 210.0;
const SESSIONS_FITS: f32 = 480.0;

fn card(ui: &mut Ui, fill: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, theme::overlay(8)))
        .corner_radius(8.0)
        .inner_margin(Margin::same(1))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            add(ui);
        });
}

/// Lo mínimo que mide cada lado cuando agentes y editor comparten el centro.
const SPLIT_MIN: f32 = 280.0;
/// El hueco entre los dos: el mismo que separa la barra lateral del centro.
const SPLIT_GAP: i8 = 4;

/// Argumento con el que se abre una ventana sin proyecto.
const NEW_WINDOW: &str = "--new-window";

/// Otra ventana es otra copia de la app.
fn new_window() -> Result<(), String> {
    let exe = crate::functions::bundle::executable().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(exe)
        .arg(NEW_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    // Se recoge al cerrarse, para no dejar un proceso zombi.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Marco transparente de un panel: deja el hueco entre tarjetas (el color de la ventana).
fn gap(left: i8, right: i8, top: i8, bottom: i8) -> Frame {
    Frame::NONE.fill(BG.get()).inner_margin(Margin {
        left,
        right,
        top,
        bottom,
    })
}

pub struct App {
    /// Dónde estaba el cursor de texto, para la tecla de menú.
    caret: Option<egui::Pos2>,
    tree: FileTree,
    /// Sección Tutti: acordeón con lo que hay en la carpeta `.tutti` del proyecto.
    tutti: TuttiView,
    editor: FileEditor,
    sidebar: Sidebar,
    /// El engranaje: ajustes y diálogos.
    settings: Settings,
    terminals: Terminals,
    footer: Footer,
    git: Git,
    graph: Graph,
    /// Selector de ramas abierto.
    picker: Option<Picker>,
    /// Generación de git que ya se llevó al explorador y cuántos cambios había.
    git_seen: u64,
    git_changes: usize,
    problems: Vec<Problem>,
    /// Servidores de lenguaje del proyecto.
    lsp: Lsp,
    /// El «Modo agentes»: si está puesto, la conversación y su panel.
    agent_mode: bool,
    chat: Chat,
    chat_panel: ChatPanel,
    chat_toolbar: chat_view::toolbar::Toolbar,
    /// Dónde está el chat: ahí aparece la barrita mientras no se mueva.
    chat_home: Rect,
    /// El apartado de «Personalización» que está abierto.
    customize: Option<chat_view::customize::Item>,
    /// La columna de chats cabe y se está viendo.
    sessions_shown: bool,
    /// Cómo estaba la barra lateral antes de entrar en «Modo agentes».
    before_agents: Option<(Tab, bool)>,
    /// Sugerencias de GitHub Copilot y si su diálogo está abierto.
    copilot: Copilot,
    copilot_dialog: bool,
    /// El formulario de Tutti estaba abierto en el fotograma anterior.
    form_tab: bool,
    /// Buscador de «Abrir archivo…».
    quick_open: Option<QuickOpen>,
    /// El diálogo «Ir a línea», con lo escrito.
    go_line: Option<String>,
    /// El selector de agentes, abierto con su atajo.
    agent_picker: Option<agent_picker::Picker>,
    search: SearchPanel,
    agents: AgentsPanel,
    panes: Panes,
    /// Lo que se ve en el centro sin nada abierto.
    welcome: Welcome,
    updater: Updater,
    /// La versión desde la que se actualizó, hasta abrir las novedades.
    updated_from: Option<String>,
    news_since: Option<String>,
    powers: PowersPanel,
    usage: UsagePanel,
    /// Reparto de tareas entre agentes (servidor MCP «tutti»); `None` si está desactivado.
    hub: Option<Hub>,
    /// El proyecto cuya sesión está puesta y lo último que se guardó de ella.
    session: Option<(std::path::PathBuf, Session)>,
    /// Ejecuta los hooks del proyecto al guardarse un archivo.
    hooks: Option<hook_run::Watcher>,
    /// Cuándo se pulsó Ctrl+K, a la espera del Ctrl+O.
    chord: Option<f64>,
    /// Pregunta por los cambios sin guardar y lo que se hará después.
    discarding: Option<(Confirm, Pending)>,
    /// Por qué proyectos se ha pasado («<» y «>»).
    navigation: navigation::History,
    /// La pantalla con el logo tras cambiar de proyecto.
    splash: Option<Splash>,
    /// Ya se contestó que se cierre la ventana.
    quitting: bool,
}

/// Lo que espera a que se decida qué hacer con los cambios sin guardar.
enum Pending {
    OpenFolder,
    CloseFolder,
    OpenProject(std::path::PathBuf),
    /// «<» y «>»: el historial solo se mueve cuando de verdad se cambia.
    PreviousProject,
    NextProject,
    CloseWindow,
}

impl Default for App {
    fn default() -> Self {
        let mut tree = FileTree::default();
        // Se abre el proyecto que se dejó abierto la última vez, salvo en una ventana nueva.
        let empty = std::env::args().any(|a| a == NEW_WINDOW);
        // `tutti <ruta>` manda sobre el último proyecto. Las pruebas reciben sus propios argumentos.
        let asked = std::env::args()
            .nth(1)
            .filter(|a| !cfg!(test) && !a.starts_with('-'))
            .and_then(|a| cli::target(&a, &std::env::current_dir().unwrap_or_default()));
        let mut editor = FileEditor::default();
        if let Some(target) = asked {
            crate::functions::storage::remember_project(&target.project);
            tree.set_root(target.project);
            if let Some(file) = target.file {
                editor.open(file);
            }
        } else if !empty && let Some(project) = crate::functions::storage::last_project() {
            tree.set_root(project);
        }
        // «<» lleva a los proyectos de otras veces, no solo a los de esta.
        let mut navigation = navigation::History::default();
        if let Some(root) = tree.root() {
            for project in crate::functions::storage::recent_projects().iter().rev() {
                navigation.visit(project);
            }
            navigation.visit(root);
        }
        Self {
            caret: None,
            tree,
            tutti: TuttiView::default(),
            editor,
            sidebar: Sidebar::default(),
            settings: Settings::default(),
            terminals: Terminals::default(),
            footer: Footer::default(),
            git: Git::default(),
            graph: Graph::default(),
            picker: None,
            git_seen: 0,
            git_changes: 0,
            problems: Vec::new(),
            lsp: Lsp::default(),
            agent_mode: crate::functions::prefs::agent_mode(),
            chat: Chat::default(),
            chat_panel: ChatPanel::default(),
            chat_toolbar: chat_view::toolbar::Toolbar::default(),
            chat_home: Rect::NOTHING,
            customize: None,
            before_agents: None,
            sessions_shown: false,
            copilot: Copilot::default(),
            copilot_dialog: false,
            form_tab: false,
            quick_open: None,
            go_line: None,
            agent_picker: None,
            search: SearchPanel::default(),
            agents: AgentsPanel::default(),
            panes: Panes::default(),
            welcome: Welcome::default(),
            updater: Updater::default(),
            updated_from: None,
            news_since: None,
            powers: PowersPanel::default(),
            usage: UsagePanel::default(),
            hub: None,
            hooks: None,
            session: None,
            chord: None,
            discarding: None,
            splash: None,
            navigation,
            quitting: false,
        }
    }
}

impl App {
    /// La app de la ventana: además arranca el reparto de tareas entre agentes.
    pub fn new(ctx: &egui::Context) -> Self {
        let mut app = Self::default();
        let wake = ctx.clone();
        app.hub = Hub::start(move || wake.request_repaint());
        app.panes.set_hub(app.hub.clone());
        app.updated_from = crate::functions::changelog::startup();
        let wake = ctx.clone();
        app.updater = Updater::start(std::sync::Arc::new(move || wake.request_repaint()));
        let wake = ctx.clone();
        app.hooks = Some(hook_run::Watcher::start(move || wake.request_repaint()));
        app
    }

    /// Abre los agentes que pide el reparto de tareas y muestra sus avisos.
    fn orchestra_events(&mut self, ctx: &egui::Context) {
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

    /// Al cambiar de proyecto reabre sus archivos; mientras, guarda los que haya abiertos.
    fn sync_session(&mut self) {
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
            }
        }
    }

    /// Vigila el proyecto abierto y hace lo que pidan sus hooks.
    fn hook_events(&mut self) {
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
    fn after_discard(&mut self, ctx: &egui::Context, pending: Pending) {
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

    fn proceed(&mut self, ctx: &egui::Context, pending: Pending) {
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
                crate::functions::storage::forget_project();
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

    fn discard_dialog(&mut self, ctx: &egui::Context) {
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

    /// Carpeta de trabajo de las terminales: el proyecto abierto o, si no hay, la carpeta personal.
    fn cwd(&self) -> std::path::PathBuf {
        self.tree
            .root()
            .map(std::path::Path::to_path_buf)
            .or_else(|| Some(crate::functions::mcp::home()).filter(|h| h.is_dir()))
            .unwrap_or_else(|| std::path::PathBuf::from("/"))
    }

    /// Junta los problemas: los de los servidores de lenguaje y los conflictos que marca git.
    fn refresh_problems(&mut self, ctx: &egui::Context) {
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

    /// El chat solo se ve en «Modo agentes» y con un proyecto abierto.
    fn chatting(&self) -> bool {
        self.chat_project().is_some()
    }

    fn chat_project(&self) -> Option<std::path::PathBuf> {
        let root = self.tree.root().filter(|_| self.agent_mode)?;
        Some(root.to_path_buf())
    }

    /// Atiende lo que llega del agente y lo que se pide desde sus paneles.
    fn chat_step(&mut self, ctx: &egui::Context) {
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
            }
        }
    }

    /// Al entrar en «Modo agentes» la barra lateral se abre en Archivos; al salir, vuelve como estaba.
    fn agent_sidebar(&mut self) {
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
    fn customize_dialog(&mut self, ctx: &egui::Context) {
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

    /// La barrita flotante del «Modo agentes», que se mueve dentro de `area`.
    fn toolbar(&mut self, ctx: &egui::Context, area: Rect) {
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
            None => {}
        }
    }

    /// La tarjeta del chat.
    fn chat_card(&mut self, ui: &mut Ui, project: &std::path::Path) {
        let area = ui.max_rect();
        let branch = self.git.status().map(|s| s.branch.clone());
        let place = chat_view::Place {
            project,
            branch: branch.as_deref(),
            compact: !self.sessions_shown,
        };
        card(ui, SURFACE.get(), |ui| {
            self.chat_panel.show(ui, &mut self.chat, &place);
        });
        self.chat_home = area;
    }

    /// El chat a la izquierda del resto del centro, si hay algo que poner al lado.
    fn chat_column(&mut self, ui: &mut Ui, project: &std::path::Path, alone: bool) {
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
    fn copilot_step(&mut self, ctx: &egui::Context) {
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

    /// Pone al día lo que depende de git: colores del explorador y marcas del editor.
    fn refresh_git(&mut self, ctx: &egui::Context) {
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

    fn git_events(&mut self, ctx: &egui::Context) {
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
                } => self.editor.open_diff(path, label, &before, &after),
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
                Event::ShowBranches => self.picker = Picker::new(&self.git),
                Event::ShowCommits => self.editor.open_graph(),
                Event::ShowFiles => self.sidebar.tab = Tab::Files,
            }
        }
    }

    /// El árbol de archivos y, fijos abajo, los roles del proyecto.
    fn explorer(&mut self, ui: &mut egui::Ui) {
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
    }

    /// Abre en un panel de agente una sesión del historial, en la carpeta donde se hizo.
    fn resume(&mut self, ctx: &egui::Context, session: &AgentSession, title: &str) {
        if self.chatting() {
            let agent = if session.command == "codex" {
                Agent::Codex
            } else {
                Agent::Claude
            };
            self.chat.resume(agent, &session.id, &session.file);
            return;
        }
        let found = crate::functions::agents::detect()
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

    fn tree_events(&mut self, ctx: &egui::Context) {
        for event in self.tree.take_events() {
            match event {
                TreeEvent::OpenFile(file) => self.open_file(file),
                TreeEvent::OpenFolder => self.after_discard(ctx, Pending::OpenFolder),
                TreeEvent::Renamed { from, to } => self.editor.rename_paths(&from, &to),
                TreeEvent::Removed(path) => self.editor.drop_paths(&path),
                TreeEvent::Changed => self.git.invalidate(),
                TreeEvent::SendToAgent(paths) => self.send_files(&paths),
                TreeEvent::Error(text) => self.footer.notify(true, text),
            }
        }
    }

    /// Lo abierto en las terminales es del proyecto que se deja: se cierra y se termina.
    fn leave_project(&mut self) {
        self.terminals.close_all();
        self.panes.close_all();
    }

    fn set_project(&mut self, dir: std::path::PathBuf) {
        if self.tree.root() != Some(dir.as_path()) {
            self.leave_project();
            self.splash = Some(Splash::new(&dir, false));
        }
        self.editor.clear();
        crate::functions::storage::remember_project(&dir);
        self.tree.set_root(dir);
        self.graph = Graph::default();
        self.picker = None;
    }

    fn open_file(&mut self, file: std::path::PathBuf) {
        if let Some(root) = self.tree.root() {
            quick_open::remember(root, &file);
        }
        self.editor.open(file); // cada pestaña conserva sus cambios: no hace falta preguntar
    }

    /// Lo que se pide desde la barra superior o con sus atajos.
    fn title_action(&mut self, ctx: &egui::Context, action: Action) {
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
                crate::functions::prefs::set("editor_full", self.agent_mode);
            }
        }
    }

    fn update_events(&mut self, ctx: &egui::Context) {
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
                        &[("v", crate::functions::changelog::VERSION)],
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

    fn update_clicked(&mut self, ctx: &egui::Context) {
        let wake: crate::functions::lsp::Wake = {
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
    fn restart(&mut self, ctx: &egui::Context) {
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

    fn welcome_event(&mut self, ctx: &egui::Context, event: welcome::Event) {
        match event {
            welcome::Event::OpenFolder => self.title_action(ctx, Action::OpenFolder),
            welcome::Event::OpenFile => self.title_action(ctx, Action::OpenFile),
            welcome::Event::NewTerminal => self.title_action(ctx, Action::NewTerminal),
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
    fn open_news(&mut self, since: Option<String>) {
        self.news_since = since;
        self.editor.open_news();
    }

    /// Los agentes a la izquierda y el editor a la derecha, cada uno en su tarjeta y con el reparto
    /// que se quiera.
    fn split_center(&mut self, ui: &mut Ui, title: Option<&str>) {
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
    fn center(&mut self, ui: &mut Ui, title: Option<&str>, opened: bool) {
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

    fn editor_area(&mut self, ui: &mut Ui, title: Option<&str>) {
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
        }
    }

    /// Escribe en el agente activo las referencias a esos archivos.
    fn send_files(&mut self, paths: &[std::path::PathBuf]) {
        let root = self.cwd();
        if self.chatting() {
            let command = self.chat.conversation.agent.command();
            let refs: Vec<String> = paths
                .iter()
                .map(|p| agent_ref::reference(command, &root, p))
                .collect();
            self.chat_panel.insert(&self.chat, &(refs.join(" ") + " "));
            return;
        }
        let sent = self.panes.current_command().map(|command| {
            let refs: Vec<String> = paths
                .iter()
                .map(|p| agent_ref::reference(command, &root, p))
                .collect();
            refs.join(" ") + " "
        });
        self.send_to_agent(sent);
    }

    /// Ctrl+L: la selección (o la línea del cursor) al agente activo.
    fn send_selection(&mut self) {
        let Some((path, lines, code)) = self.editor.selection() else {
            return;
        };
        let root = self.cwd();
        if self.chatting() {
            let command = self.chat.conversation.agent.command();
            let text = agent_ref::selection(command, &root, &path, lines, &code);
            self.chat_panel.insert(&self.chat, &text);
            return;
        }
        let text = self
            .panes
            .current_command()
            .map(|command| agent_ref::selection(command, &root, &path, lines, &code));
        self.send_to_agent(text);
    }

    fn send_to_agent(&mut self, text: Option<String>) {
        let sent = text.is_some_and(|text| self.panes.type_into_current(&text, false));
        if !sent {
            self.footer.notify(true, t("fs.noAgent").to_owned());
        }
    }

    fn go_line_dialog(&mut self, ctx: &egui::Context) {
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
    fn shortcuts(&mut self, ctx: &egui::Context) {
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

    /// El diálogo de «Abrir un agente».
    fn pick_agent(&mut self, ctx: &egui::Context) {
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

impl eframe::App for App {
    /// Nada detrás de lo que pinta la app: así las esquinas quedan transparentes.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Con la recarga en caliente, cada fotograma pasa por el código más reciente.
        #[cfg(feature = "hot")]
        dioxus_devtools::subsecond::call(|| self.draw(ui));
        #[cfg(not(feature = "hot"))]
        self.draw(ui);
        self.caret = ui.ctx().output(|o| o.ime.map(|i| i.cursor_rect.center()));
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        menu_key::apply(ctx, input, self.caret, self.tree.menu_point(ctx));
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui) {
        // Cerrar la ventana con cambios sin guardar: se pregunta antes.
        if ui.input(|i| i.viewport().close_requested()) && !self.quitting && self.editor.dirty() {
            ui.send_viewport_cmd(ViewportCommand::CancelClose);
            self.after_discard(ui.ctx(), Pending::CloseWindow);
        }

        // El fondo de la ventana, antes que nada.
        let radius = theme::window_radius(ui.ctx());
        ui.painter()
            .rect_filled(ui.ctx().content_rect(), radius, BG.get());

        self.settings.sync(ui.ctx());
        if let Some(text) = self.settings.take_notice() {
            self.footer.notify(false, text.to_owned());
        }
        self.shortcuts(ui.ctx());
        if let Some(project) = self.tree.root() {
            self.navigation.visit(project);
        }
        let state = titlebar::State {
            back: self.navigation.can_go_back(),
            forward: self.navigation.can_go_forward(),
            project: self.tree.root(),
            has_tab: self.editor.has_tab(),
            text_file: self.editor.text_path().is_some(),
            unsaved: self.editor.dirty(),
            terminals: self.terminals.any(),
            agent_mode: self.agent_mode,
            update: &self.updater.state,
            can_install: self.updater.can_install(),
        };
        if let Some(action) = titlebar::show(ui, &state) {
            self.title_action(ui.ctx(), action);
        }

        self.panes.sync();
        self.sync_session();
        self.update_events(ui.ctx());
        // Tras actualizar, las novedades: después de reabrir los archivos, para quedar delante.
        if let Some(since) = self.updated_from.take() {
            self.open_news(Some(since));
        }
        self.refresh_git(ui.ctx());
        self.refresh_problems(ui.ctx());

        // El pie va primero para ocupar todo el ancho, por debajo de las demás zonas.
        let footer_action = egui::Panel::bottom("footer")
            .exact_size(footer::HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(BG.get()).corner_radius(CornerRadius {
                sw: radius,
                se: radius,
                ..CornerRadius::ZERO
            }))
            .show(ui, |ui| self.footer.ui(ui, &self.git))
            .inner;
        match footer_action {
            Some(footer::Action::ToggleProblems) => self.terminals.toggle_problems(),
            Some(footer::Action::Branches) => self.git.push(Event::ShowBranches),
            Some(footer::Action::Sync) => self.git.sync(ui.ctx()),
            Some(footer::Action::Commits) => self.git.push(Event::ShowCommits),
            Some(footer::Action::News) => self.open_news(None),
            None => {}
        }

        // Barra lateral: iconos + sección, juntos en una tarjeta.
        let mut tree_event = None;
        // Cerrada solo quedan los iconos; usa otro id para conservar el ancho que tenía abierta.
        let base = Sidebar::bar_width() + 8.0;
        // En «Modo agentes» la barra va a la derecha y a la izquierda quedan las sesiones.
        self.agent_sidebar();
        let chatting = self.chatting();
        let right = self.settings.right || chatting;
        let side = if right {
            egui::Panel::right
        } else {
            egui::Panel::left
        };
        // En «Modo agentes» no hay columna de iconos: cerrada, no se ve nada.
        let panel = if chatting {
            side("sidebar-agents")
                .resizable(true)
                .default_size(260.0)
                .min_size(180.0)
                .max_size((ui.available_width() * 0.4).max(180.0))
        } else if self.sidebar.open {
            side("sidebar")
                .resizable(true)
                .default_size(base + 260.0)
                .min_size(base + 160.0)
                .max_size((ui.available_width() - 300.0).max(base + 160.0))
        } else {
            side("sidebar-closed").resizable(false).exact_size(base)
        };
        let panel = panel.show_separator_line(false).frame(if right {
            gap(2, 4, 0, 4)
        } else {
            gap(4, 2, 0, 4)
        });
        if !chatting || self.sidebar.open {
            panel.show(ui, |ui| {
                card(ui, PANEL.get(), |ui| {
                    let rect = ui.max_rect();
                    let size = vec2(
                        if chatting { 0.0 } else { Sidebar::bar_width() },
                        rect.height(),
                    );
                    let left = if right {
                        rect.right() - size.x
                    } else {
                        rect.left()
                    };
                    let bar = Rect::from_min_size(pos2(left, rect.top()), size);
                    if !chatting {
                        ui.scope_builder(UiBuilder::new().max_rect(bar), |ui| {
                            let settings = &mut self.settings;
                            self.sidebar.bar(ui, |ui| settings.gear(ui));
                        });
                    }
                    if self.sidebar.open {
                        let section = if right {
                            Rect::from_min_max(rect.min, pos2(bar.left(), rect.bottom()))
                        } else {
                            Rect::from_min_max(pos2(bar.right(), rect.top()), rect.max)
                        };
                        ui.scope_builder(UiBuilder::new().max_rect(section), |ui| {
                            let tab = self.sidebar.tab;
                            ui.spacing_mut().item_spacing.y = 0.0;
                            if chatting {
                                ui.add_space(8.0);
                                self.sidebar.hub_tabs(ui);
                                ui.add_space(8.0);
                            } else {
                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(14.0);
                                    ui.label(
                                        egui::RichText::new(tab.title())
                                            .size(15.0)
                                            .strong()
                                            .color(TEXT.get()),
                                    );
                                    if tab == Tab::Powers {
                                        let layout =
                                            egui::Layout::right_to_left(egui::Align::Center);
                                        ui.with_layout(layout, |ui| {
                                            ui.add_space(10.0);
                                            let source =
                                                egui::include_image!("../assets/menu/add.svg");
                                            let image = egui::Image::new(source)
                                                .tint(crate::ui::theme::MUTED.get())
                                                .fit_to_exact_size(vec2(16.0, 16.0));
                                            let button = egui::Button::image(image).frame(false);
                                            if ui
                                                .add(button)
                                                .on_hover_text(t("powers.add"))
                                                .clicked()
                                            {
                                                self.powers.add();
                                            }
                                        });
                                    }
                                });
                                ui.add_space(10.0);
                            }
                            if tab == Tab::Files {
                                self.explorer(ui);
                            } else if tab == Tab::Search {
                                let dirty = self.editor.dirty_paths();
                                self.search.show(ui, self.tree.root(), &dirty);
                            } else if tab == Tab::Agents {
                                let view: Option<std::sync::Arc<View>> =
                                    self.hub.as_ref().map(Hub::view);
                                self.agents.show(ui, view.as_deref());
                            } else if tab == Tab::Powers {
                                let root = self.tree.root().map(std::path::Path::to_path_buf);
                                if let Some(file) = self.powers.show(ui, root.as_deref()) {
                                    tree_event = Some(file);
                                }
                            } else if tab == Tab::Ai {
                                let root = self.tree.root().map(std::path::Path::to_path_buf);
                                self.copilot.refresh_quota(std::time::Instant::now());
                                let copilot = self.copilot.usage();
                                self.usage.show(ui, root.as_deref(), copilot.as_ref());
                            } else if tab == Tab::Git {
                                self.git.panel(ui);
                            } else if tab == Tab::Tutti {
                                self.tutti.set_project(self.tree.root());
                                if let Some(file) = self.tutti.ui(ui) {
                                    tree_event = Some(file);
                                }
                            }
                        });
                    }
                });
            });
        }
        if let Some(file) = tree_event {
            self.open_file(file);
        }
        for event in self.search.take_events() {
            match event {
                search::Event::Open {
                    path,
                    line,
                    col,
                    len,
                } => self.editor.open_at(path, line, col, len),
                search::Event::Replaced => {
                    self.editor.reload_clean();
                    self.git.invalidate();
                }
                search::Event::Notice { error, text } => self.footer.notify(error, text),
            }
        }
        if self.tutti.take_changed() {
            self.editor.reload_clean();
        }
        if let Some(ask) = self.tutti.take_ask() {
            let cwd = self.cwd();
            if let Err(e) = self
                .panes
                .open_with_task(ui.ctx(), &cwd, &ask.agent, &ask.prompt)
            {
                self.footer.notify(true, e);
            }
        }
        for event in self.usage.take_events() {
            match event {
                usage_view::Event::Resume { session, title } => {
                    self.resume(ui.ctx(), &session, &title);
                }
                usage_view::Event::Error(text) => self.footer.notify(true, text),
            }
        }
        for (error, text) in self.powers.take_notices() {
            self.footer.notify(error, text);
        }
        for (error, text) in self.tutti.take_notices() {
            self.footer.notify(error, text);
        }
        self.agents.dialogs(ui.ctx());
        for event in self.agents.take_events() {
            match event {
                agents::Event::Open(agent) if self.tree.root().is_some() => {
                    let cwd = self.cwd();
                    self.panes.open(ui.ctx(), &cwd, &agent);
                }
                agents::Event::Open(_) => {
                    self.footer
                        .notify(true, t("store.openProjectFirst").to_owned());
                }
                agents::Event::Notice(text) => self.footer.notify(false, text),
                agents::Event::Error(text) => self.footer.notify(true, text),
                agents::Event::OpenFile(file) => self.open_file(file),
                agents::Event::GoTo(id) => self.panes.focus_agent(&id),
                agents::Event::ClearTasks => {
                    if let Some(hub) = &self.hub {
                        hub.clear_finished();
                    }
                }
                agents::Event::RunRoles(goal) => {
                    if let (Some(hub), Some(project)) = (&self.hub, self.tree.root()) {
                        match hub.run_roles(project, &goal) {
                            Ok(text) => {
                                self.footer.notify(false, text);
                                self.agents.close_roles();
                            }
                            Err(text) => self.footer.notify(true, text),
                        }
                    }
                }
            }
        }
        self.tree.dialogs(ui.ctx());
        self.tree_events(ui.ctx());

        // La columna de chats va a toda la altura, también junto a la terminal.
        self.sessions_shown = self.chatting() && ui.available_width() >= SESSIONS_FITS;
        if let Some(project) = self.chat_project()
            && self.sessions_shown
        {
            egui::Panel::left("chat-sessions")
                .resizable(true)
                .default_size(SESSIONS.min(ui.available_width() * 0.35))
                .size_range(140.0..=(ui.available_width() * 0.5).clamp(140.0, 420.0))
                .show_separator_line(false)
                .frame(gap(4, 2, 0, 4))
                .show(ui, |ui| {
                    card(ui, SURFACE.get(), |ui| {
                        let settings = &mut self.settings;
                        self.chat_panel
                            .sessions(ui, &mut self.chat, &project, |ui| settings.row(ui));
                    });
                });
        }

        // Lo que queda entre las barras laterales: por ahí se mueve la barrita flotante.
        let middle = ui.available_rect_before_wrap();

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
                .frame(if right {
                    gap(4, 2, 2, 4)
                } else {
                    gap(2, 4, 2, 4)
                })
                .show(ui, |ui| {
                    card(ui, TERMINAL.get(), |ui| {
                        if let Some(file) = self.terminals.ui(ui, &cwd, &self.problems) {
                            self.editor.open(file);
                        }
                    });
                });
        }
        let bottom = if self.terminals.open { 2 } else { 4 };
        egui::CentralPanel::default()
            .frame(if right {
                gap(4, 2, 0, bottom)
            } else {
                gap(2, 4, 0, bottom)
            })
            .show(ui, |ui| {
                // El formulario de creación de Tutti es una pestaña más del editor.
                let title = self.tutti.form_title();
                if title.is_some() && !self.form_tab {
                    self.editor.show_extra(); // acaba de abrirse: se pone delante
                }
                self.form_tab = title.is_some();
                let opened = self.editor.take_opened();
                if let Some(project) = self.chat_project() {
                    let alone = !self.panes.any() && self.editor.is_empty() && title.is_none();
                    if alone || self.editor.is_empty() || self.panes.showing() {
                        self.editor.maximized = false;
                    }
                    if !self.editor.maximized {
                        self.chat_column(ui, &project, alone);
                    }
                    if alone {
                        return;
                    }
                }
                self.center(ui, title, opened);
            });
        if let Some(picker) = &mut self.picker
            && !picker.show(ui.ctx(), &mut self.git)
        {
            self.picker = None;
        }
        if let Some(quick) = &mut self.quick_open
            && let Some(chosen) = quick.show(ui.ctx())
        {
            self.quick_open = None;
            if let Some(file) = chosen {
                self.open_file(file);
            }
        }
        if self.editor.take_send_selection() {
            self.send_selection();
        }
        self.go_line_dialog(ui.ctx());
        self.orchestra_events(ui.ctx());
        self.hook_events();
        self.panes.poll();
        for text in self.panes.take_errors() {
            self.footer.notify(true, text);
        }
        self.git.dialogs(ui.ctx());
        self.pick_agent(ui.ctx());
        self.discard_dialog(ui.ctx());
        if self.splash.as_mut().is_some_and(|s| !s.show(ui.ctx())) {
            self.splash = None;
        }
        self.settings.dialogs(ui.ctx());
        self.toolbar(ui.ctx(), middle);
        self.customize_dialog(ui.ctx());
        self.chat_step(ui.ctx());
        self.copilot_step(ui.ctx());
        self.git_events(ui.ctx());
        resize::handles(ui);
    }
}
