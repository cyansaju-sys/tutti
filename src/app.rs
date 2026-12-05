use eframe::egui::{
    self, Color32, CornerRadius, Frame, Key, Margin, Modifiers, Rect, Stroke, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};

use crate::functions::lsp::{Lsp, Wake};
use crate::functions::orchestra::{Hub, View};
use crate::functions::problems::{self, Problem};
use crate::i18n::{t, tv};
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::theme;
use crate::ui::theme::{BG, PANEL, SURFACE, TERMINAL, TEXT};
use crate::widgets::agents::{self, AgentsPanel};
use crate::widgets::file_editor::FileEditor;
use crate::widgets::file_tree::{Action as TreeAction, FileTree, TreeEvent};
use crate::widgets::footer::{self, Footer};
use crate::widgets::git::graph::Graph;
use crate::widgets::git::picker::Picker;
use crate::widgets::git::{self as git_view, Event, Git};
use crate::widgets::panes::Panes;
use crate::widgets::quick_open::{self, QuickOpen};
use crate::widgets::resize;
use crate::widgets::search::{self, SearchPanel};
use crate::widgets::settings::Settings;
use crate::widgets::sidebar::{Sidebar, Tab};
use crate::widgets::terminal::Terminals;
use crate::widgets::titlebar::{self, Action};
use crate::widgets::tutti::TuttiView;
use crate::widgets::welcome::{self, Welcome};

/// Una zona de la ventana como «tarjeta»: fondo propio, borde fino y esquinas redondeadas.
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
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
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
    /// El formulario de Tutti estaba abierto en el fotograma anterior.
    form_tab: bool,
    /// Buscador de «Abrir archivo…».
    quick_open: Option<QuickOpen>,
    search: SearchPanel,
    agents: AgentsPanel,
    panes: Panes,
    /// Lo que se ve en el centro sin nada abierto.
    welcome: Welcome,
    /// Reparto de tareas entre agentes (servidor MCP «tutti»); `None` si está desactivado.
    hub: Option<Hub>,
    /// Cuándo se pulsó Ctrl+K, a la espera del Ctrl+O.
    chord: Option<f64>,
    /// Pregunta por los cambios sin guardar y lo que se hará después.
    discarding: Option<(Confirm, Pending)>,
    /// Ya se contestó que se cierre la ventana.
    quitting: bool,
}

/// Lo que espera a que se decida qué hacer con los cambios sin guardar.
enum Pending {
    OpenFolder,
    CloseFolder,
    OpenProject(std::path::PathBuf),
    CloseWindow,
}

impl Default for App {
    fn default() -> Self {
        let mut tree = FileTree::default();
        // Se abre el proyecto que se dejó abierto la última vez, salvo en una ventana nueva.
        let empty = std::env::args().any(|a| a == NEW_WINDOW);
        if !empty && let Some(project) = crate::functions::storage::last_project() {
            tree.set_root(project);
        }
        Self {
            tree,
            tutti: TuttiView::default(),
            editor: FileEditor::default(),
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
            form_tab: false,
            quick_open: None,
            search: SearchPanel::default(),
            agents: AgentsPanel::default(),
            panes: Panes::default(),
            welcome: Welcome::default(),
            hub: None,
            chord: None,
            discarding: None,
            quitting: false,
        }
    }
}

impl App {
    /// La app de la ventana: además arranca el reparto de tareas entre agentes.
    pub fn new(ctx: &egui::Context) -> Self {
        let mut app = Self::default();
        let ctx = ctx.clone();
        app.hub = Hub::start(move || ctx.request_repaint());
        app.panes.set_hub(app.hub.clone());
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
            Pending::CloseFolder => {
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
            .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from))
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
                Event::ShowBranches => self.picker = Picker::new(&self.git),
                Event::ShowCommits => self.editor.open_graph(),
                Event::ShowFiles => self.sidebar.tab = Tab::Files,
            }
        }
    }

    fn tree_events(&mut self, ctx: &egui::Context) {
        for event in self.tree.take_events() {
            match event {
                TreeEvent::OpenFile(file) => self.open_file(file),
                TreeEvent::OpenFolder => self.after_discard(ctx, Pending::OpenFolder),
                TreeEvent::Renamed { from, to } => self.editor.rename_paths(&from, &to),
                TreeEvent::Removed(path) => self.editor.drop_paths(&path),
                TreeEvent::Changed => self.git.invalidate(),
                TreeEvent::Error(text) => self.footer.notify(true, text),
            }
        }
    }

    fn set_project(&mut self, dir: std::path::PathBuf) {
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
            welcome::Event::MoreAgents => {
                self.sidebar.tab = Tab::Agents;
                self.sidebar.open = true;
            }
        }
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

    fn editor_area(&mut self, ui: &mut Ui, title: Option<&str>) {
        // Con el teclado en una terminal o en un agente, los atajos son suyos.
        let shortcuts = !self.terminals.has_focus(ui.ctx()) && !self.panes.has_focus(ui.ctx());
        let shown = self.editor.ui(ui, self.tree.root(), title, shortcuts);
        if shown.extra_closed {
            self.tutti.cancel_form();
        } else if shown.extra_active
            && let Some(file) = self.tutti.form_ui(ui)
        {
            self.editor.open(file);
        } else if shown.graph_active {
            self.graph.show(ui, &mut self.git);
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
        let shifted = Modifiers::COMMAND | Modifiers::SHIFT;
        // Con Mayús primero: sin ella en la combinación también se aceptaría.
        let press = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        let replace = press(shifted, Key::H);
        if replace || press(shifted, Key::F) {
            self.sidebar.tab = Tab::Search;
            self.sidebar.open = true;
            self.search.focus(replace);
            return;
        }
        let action = if press(shifted, Key::N) {
            Some(Action::NewWindow)
        } else if press(shifted, Key::P) || press(command, Key::E) {
            Some(Action::OpenFile)
        } else if press(command, Key::K) {
            self.chord = Some(now);
            None
        } else if self.chord.is_some_and(|t| now - t < 2.0) && press(command, Key::O) {
            self.chord = None;
            Some(Action::OpenFolder)
        } else if press(command, Key::Q) {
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
        let state = titlebar::State {
            project: self.tree.root(),
            has_tab: self.editor.has_tab(),
            text_file: self.editor.text_path().is_some(),
            unsaved: self.editor.dirty(),
            terminals: self.terminals.any(),
        };
        if let Some(action) = titlebar::show(ui, &state) {
            self.title_action(ui.ctx(), action);
        }

        self.panes.sync();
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
            None => {}
        }

        // Barra lateral: iconos + sección, juntos en una tarjeta.
        let mut tree_event = None;
        // Cerrada solo quedan los iconos; usa otro id para conservar el ancho que tenía abierta.
        let base = Sidebar::bar_width() + 8.0;
        let right = self.settings.right;
        let side = if right {
            egui::Panel::right
        } else {
            egui::Panel::left
        };
        let panel = if self.sidebar.open {
            side("sidebar")
                .resizable(true)
                .default_size(base + 260.0)
                .min_size(base + 160.0)
                .max_size((ui.available_width() - 300.0).max(base + 160.0))
        } else {
            side("sidebar-closed").resizable(false).exact_size(base)
        };
        panel
            .show_separator_line(false)
            .frame(if right {
                gap(2, 4, 0, 4)
            } else {
                gap(4, 2, 0, 4)
            })
            .show(ui, |ui| {
                card(ui, PANEL.get(), |ui| {
                    let rect = ui.max_rect();
                    let size = vec2(Sidebar::bar_width(), rect.height());
                    let left = if right {
                        rect.right() - size.x
                    } else {
                        rect.left()
                    };
                    let bar = Rect::from_min_size(pos2(left, rect.top()), size);
                    ui.scope_builder(UiBuilder::new().max_rect(bar), |ui| {
                        let settings = &mut self.settings;
                        self.sidebar.bar(ui, |ui| settings.gear(ui));
                    });
                    if self.sidebar.open {
                        let section = if right {
                            Rect::from_min_max(rect.min, pos2(bar.left(), rect.bottom()))
                        } else {
                            Rect::from_min_max(pos2(bar.right(), rect.top()), rect.max)
                        };
                        ui.scope_builder(UiBuilder::new().max_rect(section), |ui| {
                            let tab = self.sidebar.tab;
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.add_space(14.0);
                                ui.label(
                                    egui::RichText::new(tab.title())
                                        .size(15.0)
                                        .strong()
                                        .color(TEXT.get()),
                                );
                            });
                            ui.add_space(10.0);
                            // El resto de apartados están todavía vacíos.
                            if tab == Tab::Files {
                                self.tree.ui(ui, TreeAction::ALL);
                            } else if tab == Tab::Search {
                                let dirty = self.editor.dirty_paths();
                                self.search.show(ui, self.tree.root(), &dirty);
                            } else if tab == Tab::Agents {
                                let view: Option<std::sync::Arc<View>> =
                                    self.hub.as_ref().map(Hub::view);
                                self.agents.show(ui, self.tree.root(), view.as_deref());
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
        self.orchestra_events(ui.ctx());
        self.panes.poll();
        for text in self.panes.take_errors() {
            self.footer.notify(true, text);
        }
        self.git.dialogs(ui.ctx());
        self.discard_dialog(ui.ctx());
        self.settings.dialogs(ui.ctx());
        self.git_events(ui.ctx());
        resize::handles(ui);
    }
}
