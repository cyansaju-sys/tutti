use eframe::egui::{
    self, Color32, CornerRadius, Frame, Key, Margin, Modifiers, Rect, Stroke, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};

use crate::functions::ai::agent_ref;
use crate::functions::ai::copilot::Copilot;
use crate::functions::ai::history::Session as AgentSession;
use crate::functions::chat::{Agent, Chat};
use crate::functions::editor::lsp::{Lsp, Wake};
use crate::functions::editor::problems::{self, Problem};
use crate::functions::orchestra::{Hub, View};
use crate::functions::system::cli;
use crate::functions::system::navigation;
use crate::functions::system::scrollback::{self, Saved};
use crate::functions::system::session::{self, Session};
use crate::functions::system::update::{self, Updater};
use crate::functions::system::window_title::window_title;
use crate::functions::tutti::hook_run;
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Answer, Confirm, Kind};
use crate::ui::keys;
use crate::ui::menu_key;
use crate::ui::theme;
use crate::ui::theme::{BG, PANEL, SURFACE, TERMINAL, TEXT};
use crate::widgets::editor::file_editor::{FileEditor, GhostAnswer};
use crate::widgets::editor::file_tree::{Action as TreeAction, FileTree, TreeEvent};
use crate::widgets::editor::quick_open::{self, QuickOpen};
use crate::widgets::editor::search::{self, SearchPanel};
use crate::widgets::editor::terminal::Terminals;
use crate::widgets::features::agents::{self, AgentsPanel, picker as agent_picker};
use crate::widgets::features::automations::AutomationsPanel;
use crate::widgets::features::chat::{self as chat_view, ChatPanel};
use crate::widgets::features::git::graph::Graph;
use crate::widgets::features::git::picker::Picker;
use crate::widgets::features::git::{self as git_view, Event, Git};
use crate::widgets::features::news;
use crate::widgets::features::powers::PowersPanel;
use crate::widgets::features::settings::Settings;
use crate::widgets::features::tutti::TuttiView;
use crate::widgets::features::usage::{self as usage_view, UsagePanel};
use crate::widgets::layout::footer::{self, Footer};
use crate::widgets::layout::panes::Panes;
use crate::widgets::layout::resize;
use crate::widgets::layout::sidebar::{Sidebar, Tab};
use crate::widgets::layout::splash::Splash;
use crate::widgets::layout::titlebar::{self, Action};
use crate::widgets::layout::welcome::{self, Welcome};

mod chat;
mod git;
mod layout;
mod project;
mod window;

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
    let exe = crate::functions::system::bundle::executable().map_err(|e| e.to_string())?;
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
    /// Sugerencias de GitHub Copilot.
    copilot: Copilot,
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
    automations: AutomationsPanel,
    /// Cuándo se miró por última vez si toca lanzar alguna automatización.
    automation_checked: Option<std::time::Instant>,
    /// Reparto de tareas entre agentes (servidor MCP «tutti»); `None` si está desactivado.
    hub: Option<Hub>,
    /// El proyecto cuya sesión está puesta y lo último que se guardó de ella.
    session: Option<(std::path::PathBuf, Session)>,
    /// Cuándo se guardaron las terminales por última vez y qué se guardó.
    terminals_saved: (std::time::Instant, Saved),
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
    /// El último nombre que se le puso a la ventana.
    window_title: String,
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
        // Se abre el proyecto que se dejó abierto la última vez, salvo en una ventana nueva: la que
        // pide `--new-window` o la que arranca con otra ya abierta (otro lanzador, otra terminal).
        let empty = std::env::args().any(|a| a == NEW_WINDOW)
            || crate::functions::system::instance::another_running();
        // `tutti <ruta>` manda sobre el último proyecto. Las pruebas reciben sus propios argumentos.
        let asked = std::env::args()
            .nth(1)
            .filter(|a| !cfg!(test) && !a.starts_with('-'))
            .and_then(|a| cli::target(&a, &std::env::current_dir().unwrap_or_default()));
        let mut editor = FileEditor::default();
        if let Some(target) = asked {
            crate::functions::system::storage::remember_project(&target.project);
            tree.set_root(target.project);
            if let Some(file) = target.file {
                editor.open(file);
            }
        } else if !empty && let Some(project) = crate::functions::system::storage::last_project() {
            tree.set_root(project);
        }
        // «<» lleva a los proyectos de otras veces, no solo a los de esta.
        let mut navigation = navigation::History::default();
        if let Some(root) = tree.root() {
            for project in crate::functions::system::storage::recent_projects()
                .iter()
                .rev()
            {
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
            // Siempre se arranca en modo normal.
            agent_mode: false,
            chat: Chat::default(),
            chat_panel: ChatPanel::default(),
            chat_toolbar: chat_view::toolbar::Toolbar::default(),
            chat_home: Rect::NOTHING,
            customize: None,
            before_agents: None,
            sessions_shown: false,
            copilot: Copilot::default(),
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
            automations: AutomationsPanel::default(),
            automation_checked: None,
            hub: None,
            hooks: None,
            session: None,
            terminals_saved: (std::time::Instant::now(), Saved::default()),
            chord: None,
            discarding: None,
            splash: None,
            navigation,
            quitting: false,
            window_title: String::new(),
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
        app.updated_from = crate::functions::system::changelog::startup();
        let wake = ctx.clone();
        app.updater = Updater::start(std::sync::Arc::new(move || wake.request_repaint()));
        let wake = ctx.clone();
        app.hooks = Some(hook_run::Watcher::start(move || wake.request_repaint()));
        app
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

    fn on_exit(&mut self) {
        self.save_terminals();
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        menu_key::apply(ctx, input, self.caret, self.tree.menu_point(ctx));
    }
}

impl App {
    /// Pone en la ventana la conversación (en modo agente) o el archivo de delante, y el proyecto.
    fn sync_window_title(&mut self, ctx: &egui::Context) {
        let item = if self.agent_mode {
            self.chat.title()
        } else {
            self.editor
                .text_path()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
        };
        let title = window_title(item.as_deref(), self.tree.root());
        if title != self.window_title {
            self.window_title.clone_from(&title);
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }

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
        crate::ui::image_preview::show(ui.ctx());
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
            update: &self.updater.state,
            can_install: self.updater.can_install(),
        };
        if let Some(action) = titlebar::show(ui, &state) {
            self.title_action(ui.ctx(), action);
        }

        self.panes.sync();
        self.sync_session(ui.ctx());
        self.sync_window_title(ui.ctx());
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
                    self.sidebar.git_changes = self.git_changes;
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
                                                egui::include_image!("../../assets/menu/add.svg");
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
            if self.chatting() {
                // En modo agente la petición va al chat, sin abrir una terminal.
                self.deliver(&ask.prompt, true);
            } else {
                let cwd = self.cwd();
                if let Err(e) = self
                    .panes
                    .open_with_task(ui.ctx(), &cwd, &ask.agent, &ask.prompt)
                {
                    self.footer.notify(true, e);
                }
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
            // Maximizado ocupa todo el hueco y usa otro id: así el tamaño que tenía el panel se conserva
            // al restaurarlo.
            let panel = if self.terminals.maximized {
                egui::Panel::bottom("terminal-max")
                    .resizable(false)
                    .exact_size(height.max(90.0))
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
                self.editor.agent_mode = self.chat_project().is_some();
                let opened = self.editor.take_opened();
                if let Some(project) = self.chat_project() {
                    let alone = !self.panes.any() && self.editor.is_empty() && title.is_none();
                    if alone || self.editor.is_empty() || self.panes.showing() {
                        self.editor.maximized = false;
                    }
                    // Las automatizaciones ocupan todo el ancho: el chat vuelve al cerrar su pestaña.
                    if !self.editor.maximized && !self.editor.automations_front() {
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
        self.settings.dialogs(ui.ctx(), &mut self.copilot);
        self.toolbar(ui.ctx(), middle);
        self.customize_dialog(ui.ctx());
        self.chat_step(ui.ctx());
        self.automation_tick(ui.ctx());
        self.copilot_step(ui.ctx());
        self.git_events(ui.ctx());
        resize::handles(ui);
    }
}
