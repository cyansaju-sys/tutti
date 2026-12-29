//! Git en la ventana: el estado del repositorio (leído en segundo plano), el apartado de la barra
//! lateral y lo que las demás vistas (grafo, ramas, pie, editor) le piden.

pub mod diff;
pub mod file_log;
pub mod graph;
mod mini_graph;
pub mod picker;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Key, Painter, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

use crate::functions::git::history::Commit as LogCommit;
use crate::functions::git::{self, Blame, File, HunkAction, Mark, Status, message};
use crate::functions::system::storage;
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Answer, Confirm, Kind as ButtonKind};
use crate::ui::glyphs::chevron;
use crate::ui::icons;
use crate::ui::splitter;
use crate::ui::theme::{
    ACCENT, ACCENT_BG, BG, DANGER, GIT_ADDED, GIT_CONFLICT, GIT_DELETED, GIT_MODIFIED, GIT_STAGED,
    LINE, MUTED, TEXT, overlay,
};
use crate::widgets::layout::menu;

const REFRESH: Duration = Duration::from_secs(2);
const ROW: f32 = 24.0;
const SECTION: f32 = 22.0;
/// El poco aire que hay encima de cada sección.
const GAP: f32 = 4.0;
const GRAPH_HEIGHT: &str = "tutti.git.graph.height";

pub fn code_color(code: char) -> Color32 {
    match code {
        'M' => GIT_MODIFIED.get(),
        'D' => GIT_DELETED.get(),
        'C' => GIT_CONFLICT.get(),
        _ => GIT_ADDED.get(),
    }
}

/// Lo que git le pide a la aplicación.
pub enum Event {
    Notice {
        error: bool,
        text: String,
    },
    /// Los archivos del disco pueden ser otros.
    FilesChanged,
    OpenFile(PathBuf),
    OpenDiff {
        path: PathBuf,
        label: String,
        before: String,
        after: String,
        /// Para preparar, quitar o descartar bloques; `None` si solo se mira.
        source: Option<git::diff::Source>,
    },
    OpenProject(PathBuf),
    /// Un agente que trabaje en otro árbol de trabajo, sin cambiar de proyecto.
    OpenAgentIn {
        dir: PathBuf,
        label: String,
        agent: crate::functions::ai::agents::Agent,
    },
    /// Los commits que tocaron un archivo.
    OpenFileLog {
        top: PathBuf,
        path: String,
        commits: Vec<LogCommit>,
    },
    ShowBranches,
    ShowCommits,
    ShowFiles,
}

/// Marcas del margen y autores de un archivo.
#[derive(Default)]
pub struct FileInfo {
    pub marks: std::collections::BTreeMap<usize, Mark>,
    pub blame: Option<Blame>,
}

struct Task {
    /// Lo que se está haciendo («Subiendo…»).
    label: &'static str,
    done: Option<&'static str>,
    clears_message: bool,
    result: Receiver<Result<(), String>>,
}

#[derive(Default)]
pub struct Git {
    root: Option<PathBuf>,
    status: Option<Status>,
    /// Ya llegó la primera lectura del estado.
    loaded: bool,
    reading: Option<Receiver<Option<Status>>>,
    read_at: Option<Instant>,
    task: Option<Task>,
    events: Vec<Event>,
    /// Sube cada vez que cambia algo; quien guarda datos derivados la compara.
    generation: u64,
    info: HashMap<PathBuf, (u64, Arc<FileInfo>)>,
    reading_info: Option<(PathBuf, u64, Receiver<FileInfo>)>,
    message: String,
    /// El mensaje que se está pidiendo a un agente, y cómo cancelarlo.
    writing: Option<Writing>,
    /// Rama de la que ya se consultó el remoto al abrir el apartado.
    fetched: Option<String>,
    discarding: Option<Discard>,
    /// Comparación que se vuelve a abrir cuando acaba de aplicarse un bloque.
    reopen: Option<(String, bool)>,
    /// Pregunta abierta desde el historial de un archivo (nombre o confirmación).
    log_ask: Option<LogAsk>,
    /// Historial de un archivo que se está leyendo.
    reading_log: Option<FileLog>,
    graph: mini_graph::MiniGraph,
    /// Alto del grafo, si se ha arrastrado su borde.
    graph_height: Option<f32>,
}

/// El mensaje y quién lo escribió (o por qué no se pudo), y la señal para cancelarlo.
type Writing = (Receiver<Result<(String, String), String>>, Arc<AtomicBool>);

/// Lo que se pregunta antes de operar sobre un commit del historial de un archivo.
enum LogAsk {
    Name {
        tag: bool,
        commit: LogCommit,
        name: String,
    },
    Confirm {
        op: git::history::Operation,
        commit: LogCommit,
        question: Confirm,
    },
}

/// Archivo (relativo a la raíz de git) y su historial en camino.
type FileLog = (String, Receiver<Vec<LogCommit>>);

/// Cambios que se van a descartar, a la espera de que se confirme.
struct Discard {
    question: Confirm,
    tracked: Vec<String>,
    fresh: Vec<String>,
}

/// Ejecuta en otro hilo y redibuja al acabar.
fn background<T: Send + 'static>(
    ctx: &egui::Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (send, receive) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = send.send(work());
        ctx.request_repaint();
    });
    receive
}

impl Git {
    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn busy(&self) -> Option<&'static str> {
        self.task.as_ref().map(|t| t.label)
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn push(&mut self, event: Event) {
        self.events.push(event);
    }

    /// Carpeta donde se ejecutan las órdenes: la raíz del repositorio.
    pub fn top(&self) -> Option<PathBuf> {
        self.status.as_ref().map(|s| s.top.clone())
    }

    /// Se guardó un archivo u ocurrió algo: se vuelve a leer ya.
    pub fn invalidate(&mut self) {
        self.read_at = None;
        self.generation += 1;
    }

    /// Una vez por fotograma: recoge lo que acabó y vuelve a leer el estado cuando toca.
    pub fn poll(&mut self, ctx: &egui::Context, root: Option<&Path>) {
        if self.root.as_deref() != root {
            let events = std::mem::take(&mut self.events);
            *self = Self {
                root: root.map(Path::to_path_buf),
                generation: self.generation + 1,
                events,
                ..Self::default()
            };
        }
        if let Some(task) = &self.task
            && let Ok(result) = task.result.try_recv()
        {
            match result {
                Ok(()) => {
                    if task.clears_message {
                        self.message.clear();
                    }
                    if let Some(done) = task.done {
                        self.events.push(Event::Notice {
                            error: false,
                            text: done.to_owned(),
                        });
                    }
                }
                Err(e) => self.events.push(Event::Notice {
                    error: true,
                    text: format!("{} {e}", task.label.trim_end_matches('…')),
                }),
            }
            self.task = None;
            self.events.push(Event::FilesChanged);
            self.invalidate();
            if let Some((path, staged)) = self.reopen.take() {
                let file = File {
                    path,
                    index: None,
                    work: None,
                    code: 'M',
                };
                self.open_diff(&file, staged);
            }
        }
        if let Some((path, reading)) = &self.reading_log
            && let Ok(commits) = reading.try_recv()
        {
            if let Some(top) = self.top() {
                self.events.push(Event::OpenFileLog {
                    top,
                    path: path.clone(),
                    commits,
                });
            }
            self.reading_log = None;
        }
        if let Some(reading) = &self.reading
            && let Ok(status) = reading.try_recv()
        {
            self.reading = None;
            self.loaded = true;
            if status != self.status {
                self.status = status;
                self.generation += 1;
            }
        }
        if let Some((path, generation, reading)) = &self.reading_info
            && let Ok(info) = reading.try_recv()
        {
            self.info
                .insert(path.clone(), (*generation, Arc::new(info)));
            self.reading_info = None;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.reading.is_none() && self.read_at.is_none_or(|t| t.elapsed() >= REFRESH) {
            self.read_at = Some(Instant::now());
            self.reading = Some(background(ctx, move || git::status(&root)));
        }
        ctx.request_repaint_after(REFRESH);
    }

    /// Marcas y autores de un archivo; se rehacen en segundo plano cuando algo cambia.
    pub fn file_info(&mut self, ctx: &egui::Context, path: &Path) -> Option<Arc<FileInfo>> {
        self.status.as_ref()?;
        let cached = self.info.get(path);
        if self.reading_info.is_none() && cached.is_none_or(|(g, _)| *g != self.generation) {
            let file = path.to_path_buf();
            let receive = background(ctx, move || {
                let (marks, blame) = git::file_info(&file);
                FileInfo { marks, blame }
            });
            self.reading_info = Some((path.to_path_buf(), self.generation, receive));
        }
        cached.map(|(_, info)| info.clone())
    }

    /// Lanza una orden en segundo plano; si ya hay otra en marcha, no hace nada.
    pub fn run(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        done: Option<&'static str>,
        action: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        let (None, Some(top)) = (&self.task, self.top()) else {
            return;
        };
        self.task = Some(Task {
            label,
            done,
            clears_message: false,
            result: background(ctx, move || action(&top)),
        });
    }

    /// Como `run`, y al salir bien vacía la caja del mensaje.
    fn run_commit(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        action: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        if self.task.is_some() {
            return;
        }
        self.run(ctx, label, None, action);
        if let Some(task) = &mut self.task {
            task.clears_message = true;
        }
    }

    fn notice(&mut self, text: &str) {
        self.events.push(Event::Notice {
            error: true,
            text: text.to_owned(),
        });
    }

    /// Baja lo que falte, sube lo pendiente y, si no hay nada, solo consulta el remoto.
    pub fn sync(&mut self, ctx: &egui::Context) {
        let Some(status) = &self.status else {
            return;
        };
        if !status.has_remote {
            return self.notice(t("git.noRemote"));
        }
        let (upstream, ahead, behind) = (status.has_upstream, status.ahead, status.behind);
        self.run(ctx, t("git.syncing"), None, move |top| {
            if upstream && behind > 0 {
                git::pull(top)?;
            }
            if ahead > 0 || !upstream {
                git::push(top)?;
            }
            if upstream && behind == 0 && ahead == 0 {
                git::fetch(top)?;
            }
            Ok(())
        });
    }

    fn commit(&mut self, ctx: &egui::Context, mode: Commit) {
        let Some(status) = &self.status else {
            return;
        };
        let message = self.message.trim().to_owned();
        if message.is_empty() && mode != Commit::Amend {
            return self.notice(t("git.writeMessage"));
        }
        if !status.has_remote && matches!(mode, Commit::Push | Commit::Sync) {
            return self.notice(t("git.noRemote"));
        }
        let upstream = status.has_upstream;
        self.run_commit(ctx, t("git.committing"), move |top| {
            git::commit(top, &message, mode == Commit::Amend)?;
            if mode == Commit::Sync && upstream {
                git::pull(top)?;
            }
            if matches!(mode, Commit::Push | Commit::Sync) {
                git::push(top)?;
            }
            Ok(())
        });
    }

    /// Las diferencias de un archivo: lo preparado contra HEAD, o el disco contra lo preparado.
    fn open_diff(&mut self, file: &File, staged: bool) {
        let Some(top) = self.top() else {
            return;
        };
        let path = top.join(&file.path);
        let (label, before, after) = if staged {
            (
                t("git.diffStaged"),
                git::show(&top, "HEAD", &file.path),
                git::show(&top, "", &file.path),
            )
        } else {
            let before = git::show(&top, "", &file.path);
            let after = std::fs::read(&path)
                .ok()
                .map(|b| String::from_utf8_lossy(&b).into_owned());
            (t("git.diffUnstaged"), before, after)
        };
        // Un archivo nuevo o borrado no tiene bloques que repartir.
        let source = match (&before, &after) {
            (Some(b), Some(a)) => Some(git::diff::Source {
                top: top.clone(),
                path: file.path.clone(),
                staged,
                before: b.clone(),
                after: a.clone(),
            }),
            _ => None,
        };
        self.events.push(Event::OpenDiff {
            path,
            label: label.into(),
            before: before.unwrap_or_default(),
            after: after.unwrap_or_default(),
            source,
        });
    }

    /// Prepara, quita o descarta un bloque de una comparación y la vuelve a abrir con lo que queda.
    pub fn hunk(
        &mut self,
        ctx: &egui::Context,
        source: git::diff::Source,
        index: usize,
        action: HunkAction,
    ) {
        if self.task.is_some() {
            return;
        }
        let label = match action {
            HunkAction::Stage => t("git.hunkStaging"),
            HunkAction::Unstage => t("git.hunkUnstaging"),
            HunkAction::Discard => t("git.hunkDiscarding"),
        };
        let (path, staged) = (source.path.clone(), source.staged);
        self.run(ctx, label, None, move |top| {
            git::apply_hunk(
                top,
                &source.path,
                &source.before,
                &source.after,
                index,
                action,
            )
        });
        if self.task.is_some() {
            self.reopen = Some((path, staged));
        }
    }

    /// Lee en segundo plano los commits que tocaron un archivo y abre su lista.
    pub fn file_history(&mut self, ctx: &egui::Context, file: PathBuf) {
        let Some(top) = self.top() else {
            return self.notice(t("git.openProject"));
        };
        let Ok(rel) = file.strip_prefix(&top) else {
            return;
        };
        let rel = rel.to_string_lossy().into_owned();
        let path = rel.clone();
        self.reading_log = Some((
            path,
            background(ctx, move || git::history::file_log(&top, &rel)),
        ));
    }

    /// Atiende lo pedido en la lista de un archivo: ver el diff, copiar, operar o refrescar.
    pub fn log_action(
        &mut self,
        ctx: &egui::Context,
        request: crate::widgets::editor::file_editor::LogRequest,
    ) {
        use file_log::Action;
        let crate::widgets::editor::file_editor::LogRequest {
            top,
            path,
            commit,
            action,
        } = request;
        match action {
            Action::Open => self.open_commit_file(&top, &path, &commit),
            Action::CopyHash => ctx.copy_text(commit.hash.clone()),
            Action::Refresh => self.file_history(ctx, top.join(path)),
            Action::Tag | Action::Branch => {
                self.log_ask = Some(LogAsk::Name {
                    tag: action == Action::Tag,
                    commit,
                    name: String::new(),
                });
            }
            Action::Soft | Action::Hard => {
                let hard = action == Action::Hard;
                let key = if hard { "fl.hardAsk" } else { "fl.softAsk" };
                let message = tv(
                    key,
                    &[("hash", commit.short()), ("subject", &commit.subject)],
                );
                let mut question = Confirm::new(message, t("gg.accept"));
                if hard {
                    question = question.danger();
                }
                let op = if hard {
                    git::history::Operation::ResetHard
                } else {
                    git::history::Operation::ResetSoft
                };
                self.log_ask = Some(LogAsk::Confirm {
                    op,
                    commit,
                    question,
                });
            }
        }
    }

    /// Los cuadros de nombre y de confirmación que abre la lista de un archivo.
    fn log_dialogs(&mut self, ctx: &egui::Context) {
        let mut chosen = None;
        let mut close = false;
        match &mut self.log_ask {
            None => return,
            Some(LogAsk::Confirm {
                op,
                commit,
                question,
            }) => match question.show(ctx) {
                Some(Answer::Accept) => chosen = Some((op.clone(), commit.clone())),
                Some(_) => close = true,
                None => {}
            },
            Some(LogAsk::Name { tag, commit, name }) => {
                let title = if *tag {
                    t("fl.tagTitle")
                } else {
                    t("gg.createBranchTitle")
                };
                let closed = dialog::show(ctx, "file-log-name", 400.0, Some(title), |ui| {
                    dialog::text(
                        ui,
                        tv(
                            "gg.atCommit",
                            &[("hash", commit.short()), ("subject", &commit.subject)],
                        ),
                    );
                    let hint = if *tag {
                        t("gg.namePlaceholderTag")
                    } else {
                        t("gg.namePlaceholderBranch")
                    };
                    let input = dialog::field(ui, name, hint);
                    let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.memory(|m| m.focused().is_none()) {
                        input.request_focus();
                    }
                    let valid = git::branches::valid_name(name);
                    dialog::actions(ui, |ui| {
                        let create = dialog::button(ui, t("gg.create"), ButtonKind::Primary, valid)
                            .clicked();
                        if (create || enter) && valid {
                            let op = if *tag {
                                git::history::Operation::Tag(name.clone())
                            } else {
                                git::history::Operation::Branch(name.clone())
                            };
                            chosen = Some((op, commit.clone()));
                        }
                        if dialog::button(ui, t("dlg.cancel"), ButtonKind::Ghost, true).clicked() {
                            close = true;
                        }
                    });
                });
                close |= closed;
            }
        }
        if chosen.is_some() || close {
            self.log_ask = None;
        }
        if let Some((op, commit)) = chosen {
            self.run(ctx, t("git.running"), Some(t("git.opDone")), move |top| {
                git::history::operate(top, &op, &commit)
            });
        }
    }

    /// Abre lo que cambió un commit en un archivo, como hace el grafo.
    pub fn open_commit_file(&mut self, top: &Path, path: &str, commit: &LogCommit) {
        let parent = commit.parents.first();
        let before = parent.and_then(|p| git::show(top, p, path));
        let after = git::show(top, &commit.hash, path);
        let label = match parent {
            Some(p) => format!("{} → {}", p.get(..7).unwrap_or(p), commit.short()),
            None => tv("gg.initial", &[("hash", commit.short())]),
        };
        self.events.push(Event::OpenDiff {
            path: top.join(path),
            label,
            before: before.unwrap_or_default(),
            after: after.unwrap_or_default(),
            source: None,
        });
    }

    fn discard(&mut self, ctx: &egui::Context, files: &[File]) {
        let fresh: Vec<String> = files
            .iter()
            .filter(|f| f.untracked())
            .map(|f| f.path.clone())
            .collect();
        let tracked: Vec<String> = files
            .iter()
            .filter(|f| !f.untracked())
            .map(|f| f.path.clone())
            .collect();
        let text = match files {
            [one] if one.untracked() => tv("git.discardNew", &[("name", &one.path)]),
            [one] => tv("git.discardOne", &[("name", &one.path)]),
            _ => {
                let mut text = tv("git.discardMany", &[("n", &files.len().to_string())]);
                if !fresh.is_empty() {
                    text += " ";
                    text += &tv("git.discardManyNew", &[("n", &fresh.len().to_string())]);
                }
                text
            }
        };
        let question = Confirm::new(text, t("git.discard"))
            .title(t("git.discardTitle"))
            .danger();
        self.discarding = Some(Discard {
            question,
            tracked,
            fresh,
        });
        ctx.request_repaint();
    }

    /// Las preguntas pendientes; se llama cada fotograma, se vea o no el apartado.
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        self.log_dialogs(ctx);
        let Some(discard) = &mut self.discarding else {
            return;
        };
        let Some(answer) = discard.question.show(ctx) else {
            return;
        };
        if let Some(Discard { tracked, fresh, .. }) = self.discarding.take()
            && answer == Answer::Accept
        {
            self.run(
                ctx,
                t("git.discarding"),
                Some(t("git.discardDone")),
                move |top| git::discard(top, &tracked, &fresh),
            );
        }
    }

    /// El apartado «Git» de la barra lateral.
    pub fn panel(&mut self, ui: &mut Ui) {
        let Some(status) = self.status.clone() else {
            let text = if self.root.is_none() {
                t("git.openProject")
            } else if self.loaded {
                t("git.noRepo")
            } else {
                t("git.reading")
            };
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(egui::RichText::new(text).size(12.0).color(MUTED.get()));
            });
            return;
        };
        let ctx = ui.ctx().clone();
        // Al abrir el apartado se consulta el remoto para saber si hay cambios que traer.
        if status.has_upstream
            && self.task.is_none()
            && self.fetched.as_deref() != Some(&status.branch)
        {
            self.fetched = Some(status.branch.clone());
            self.run(&ctx, t("git.fetching"), None, git::fetch);
        }

        // Arriba los cambios y, pegado abajo, el grafo; cada uno se pliega con su flecha.
        let mut area = ui.available_rect_before_wrap().shrink2(vec2(6.0, 0.0));
        area.min.y += GAP;
        // Lo plegado se queda en su cabecera y lo abierto usa el resto; con las dos plegadas,
        // las cabeceras van seguidas.
        let (changes_closed, graph_closed) = (collapsed("panel"), collapsed("graph"));
        let split = if changes_closed {
            area.top() + SECTION + GAP
        } else if graph_closed {
            area.bottom() - SECTION
        } else {
            let height = self
                .graph_height
                .or_else(|| storage::get(GRAPH_HEIGHT)?.parse().ok())
                .unwrap_or(area.height() * 0.4);
            area.bottom() - clamp_graph(height, area.height())
        };
        let (top, bottom) = area.split_top_bottom_at_y(split);
        let top = top.with_max_y(split - GAP);
        let child = |ui: &mut Ui, rect: Rect| {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            child.spacing_mut().item_spacing.y = 6.0;
            child
        };

        let mut changes = child(ui, top);
        let (_, open) = section(&mut changes, "panel", t("git.groupChanges"), 0.0);
        if open {
            self.commit_box(&mut changes, &status);
            if !status.has_remote {
                changes.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(t("git.noRemote"))
                            .size(10.0)
                            .color(MUTED.get()),
                    );
                });
            }
            if status.files.iter().any(|f| f.code == 'C') {
                self.conflict_banner(&mut changes);
            }
            self.file_lists(&mut changes, &status);
        }

        self.graph_section(&mut child(ui, bottom), &status);
        // Con las dos abiertas, el hueco entre ellas se arrastra para repartir el alto.
        if !changes_closed && !graph_closed {
            self.resize_graph(ui, area, split);
        } else {
            let rect = Rect::from_x_y_ranges(area.x_range(), split - GAP..=split);
            splitter::line(ui, rect);
        }
        ui.allocate_rect(area, Sense::hover());
    }

    fn resize_graph(&mut self, ui: &mut Ui, area: Rect, split: f32) {
        let handle = Rect::from_x_y_ranges(area.x_range(), split - GAP - 2.0..=split + 2.0);
        let response = splitter::handle(ui, handle, Id::unique("git-graph-resize"));
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.graph_height = Some(clamp_graph(area.bottom() - pointer.y, area.height()));
        }
        if response.drag_stopped()
            && let Some(height) = self.graph_height
        {
            storage::set(GRAPH_HEIGHT, &height.to_string());
        }
        if response.double_clicked() {
            self.graph_height = None;
            storage::set(GRAPH_HEIGHT, "");
        }
    }

    /// El grafo, con traer, subir y abrirlo entero en la cabecera.
    fn graph_section(&mut self, ui: &mut Ui, status: &Status) {
        let ctx = ui.ctx().clone();
        let (head, open) = section(ui, "graph", t("git.graph"), 66.0);
        let mut right = head.right();
        if icon_button(
            ui,
            &mut right,
            head,
            t("git.openGraph"),
            icon_open,
            ACCENT.get(),
        ) {
            self.events.push(Event::ShowCommits);
        }
        if status.has_remote {
            if icon_button(
                ui,
                &mut right,
                head,
                t("git.pushHint"),
                icon_push,
                ACCENT.get(),
            ) {
                self.run(&ctx, t("git.pushing"), None, git::push);
            }
            if icon_button(
                ui,
                &mut right,
                head,
                t("git.pullTip"),
                icon_pull,
                ACCENT.get(),
            ) {
                self.run(&ctx, t("git.pulling"), None, git::pull);
            }
        }
        if open
            && let Some(top) = self.top()
            && self
                .graph
                .show(ui, &top, self.generation, status.files.len())
        {
            self.events.push(Event::ShowCommits);
        }
    }

    /// Pide el mensaje a un agente; si ya se está pidiendo, lo cancela.
    fn suggest_message(&mut self, ctx: &egui::Context) {
        if let Some((_, cancel)) = self.writing.take() {
            cancel.store(true, Ordering::Relaxed);
            return;
        }
        let Some(top) = self.status.as_ref().map(|s| s.top.clone()) else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let result = background(ctx, move || message::suggest(&top, &flag));
        self.writing = Some((result, cancel));
    }

    fn take_message(&mut self) {
        let Some((result, _)) = &self.writing else {
            return;
        };
        let Ok(result) = result.try_recv() else {
            return;
        };
        self.writing = None;
        match result {
            Ok((text, agent)) => {
                self.message = text;
                self.events.push(Event::Notice {
                    error: false,
                    text: tv("git.messageBy", &[("agent", &agent)]),
                });
            }
            Err(text) => self.events.push(Event::Notice { error: true, text }),
        }
    }

    /// La varita, dentro de la caja del mensaje, arriba a la derecha. Redactando late y, al
    /// pulsarla, cancela.
    fn suggest_button(&mut self, ui: &mut Ui, boxed: Rect) {
        let writing = self.writing.is_some();
        let rect = Rect::from_min_size(
            egui::pos2(boxed.right() - 25.0, boxed.top() + 1.0),
            vec2(24.0, 24.0),
        );
        let response = ui.interact(rect, Id::unique("git-suggest"), Sense::click());
        let tint = if writing {
            let time = ui.input(|i| i.time);
            ui.ctx().request_repaint();
            ACCENT
                .get()
                .gamma_multiply(0.7 + 0.3 * (time * 5.0).sin() as f32)
        } else if response.hovered() {
            ACCENT.get()
        } else {
            MUTED.get()
        };
        egui::Image::new(egui::include_image!(
            "../../../../assets/menu/auto_awesome.svg"
        ))
        .tint(tint)
        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(14.0, 14.0)));
        if writing {
            // Un arco que gira alrededor de la estrella mientras se redacta.
            let time = ui.input(|i| i.time) as f32;
            let start = time * std::f32::consts::TAU * 1.2;
            let sweep = std::f32::consts::TAU * 0.7;
            let points: Vec<_> = (0..=24)
                .map(|n| {
                    let angle = start + sweep * n as f32 / 24.0;
                    rect.center() + vec2(angle.cos(), angle.sin()) * 10.0
                })
                .collect();
            ui.painter()
                .add(egui::Shape::line(points, Stroke::new(1.5, ACCENT.get())));
        }
        let tip = if writing {
            t("git.cancelWriting")
        } else {
            t("git.generateTip")
        };
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip)
            .clicked()
        {
            self.suggest_message(ui.ctx());
        }
    }

    /// El mensaje y, debajo, el botón único (Commit, Pull o Push según toque) con sus variantes.
    fn commit_box(&mut self, ui: &mut Ui, status: &Status) {
        self.take_message();
        let ctx = ui.ctx().clone();
        let id = Id::unique("git-message");
        // Enter confirma; Mayús+Enter salta de línea. Se consume antes de que la caja lo vea.
        let enter = ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        egui::Frame::NONE
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let focused = ui.memory(|m| m.has_focus(id));
                let border = if focused { ACCENT.get() } else { LINE.get() };
                let message = egui::Frame::NONE
                    .fill(overlay(8))
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(6.0);
                let boxed = message.show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("git-message-scroll")
                        .max_height(72.0)
                        .show(ui, |ui| {
                            ui.add(
                                TextEdit::multiline(&mut self.message)
                                    .id(id)
                                    .hint_text(t("git.messagePlaceholder"))
                                    .font(FontId::proportional(12.0))
                                    .text_color(TEXT.get())
                                    // A la derecha queda el hueco de la varita.
                                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                                        left: 6,
                                        right: 26,
                                        top: 6,
                                        bottom: 6,
                                    }))
                                    .desired_rows(1)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                });
                self.suggest_button(ui, boxed.response.rect);

                let written = !self.message.trim().is_empty();
                // Una rama recién creada todavía no está en el remoto (con HEAD suelto no hay rama).
                let unpublished =
                    status.has_remote && !status.has_upstream && status.branch != "HEAD";
                let can_push = status.ahead > 0;
                let behind_hint = tv("git.behindHint", &[("n", &status.behind.to_string())]);
                let behind_hint = behind_hint.as_str();
                let (label, ready, hint) = if !status.has_remote {
                    ("Commit".to_owned(), written, t("git.noRemoteOnlyCommit"))
                } else if written {
                    ("Commit".to_owned(), true, t("git.commitHint"))
                } else if unpublished {
                    (t("git.publish").to_owned(), true, t("git.publishHint"))
                } else if status.has_upstream && status.behind > 0 {
                    (format!("Pull {}", status.behind), true, behind_hint)
                } else if can_push {
                    let count = if status.ahead > 0 {
                        format!("Push {}", status.ahead)
                    } else {
                        "Push".into()
                    };
                    (count, true, t("git.pushHint"))
                } else {
                    ("Commit".to_owned(), false, t("git.writeHint"))
                };
                let busy = self.busy();

                let (row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
                let (main, more) = row.split_left_right_at_x(row.right() - 24.0);
                let main_response = ui.interact(main, Id::unique("git-main"), Sense::click());
                let more_response = ui.interact(more, Id::unique("git-more"), Sense::click());
                // Sin nada que hacer, el mismo color pero apagado.
                let fill = if ready {
                    ACCENT.get()
                } else {
                    ACCENT.get().gamma_multiply(0.18)
                };
                let color = if ready { BG.get() } else { MUTED.get() };
                let p = ui.painter();
                p.rect_filled(row, 6.0, fill);
                // Son dos mitades del mismo botón: por donde se tocan, el resalte va recto.
                let left = egui::CornerRadius {
                    nw: 6,
                    sw: 6,
                    ne: 0,
                    se: 0,
                };
                let right = egui::CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 6,
                    se: 6,
                };
                if main_response.hovered() {
                    p.rect_filled(main, left, overlay(30));
                }
                if more_response.hovered() {
                    p.rect_filled(more, right, overlay(30));
                }
                p.vline(
                    more.left(),
                    more.y_range().shrink(3.0),
                    Stroke::new(1.0, color.gamma_multiply(0.4)),
                );
                let text = p.text(
                    main.center() + vec2(8.0, 0.0),
                    Align2::CENTER_CENTER,
                    busy.unwrap_or(&label),
                    FontId::proportional(12.0),
                    color,
                );
                let check = pos2(text.left() - 10.0, main.center().y);
                line(p, check, &[(-4.5, 0.0), (-1.5, 3.0), (4.5, -3.5)], color);
                chevron(p, more.center(), true, color);

                if busy.is_none() && (main_response.on_hover_text(hint).clicked() || enter) {
                    if written {
                        self.commit(&ctx, Commit::Only);
                    } else if !status.has_remote {
                        self.notice(t("git.noRemote"));
                    } else if unpublished {
                        self.run(&ctx, t("git.publishing"), None, git::push);
                    } else if status.has_upstream && status.behind > 0 {
                        self.run(&ctx, t("git.pulling"), None, git::pull);
                    } else if can_push {
                        self.run(&ctx, t("git.pushing"), None, git::push);
                    } else {
                        self.notice(t("git.writeMessage"));
                    }
                }
                egui::Popup::menu(&more_response.on_hover_text(t("git.cmMore"))).show(|ui| {
                    ui.set_width(230.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (text, mode) in [
                        (t("git.cmCommit"), Commit::Only),
                        (t("git.cmAmend"), Commit::Amend),
                        (t("git.cmPush"), Commit::Push),
                        (t("git.cmSync"), Commit::Sync),
                    ] {
                        if mode == Commit::Push {
                            menu::separator(ui);
                        }
                        if menu::item(ui, text, None, busy.is_none()).clicked() {
                            self.commit(&ctx, mode);
                        }
                    }
                });
            });
    }

    fn conflict_banner(&mut self, ui: &mut Ui) {
        egui::Frame::NONE
            .fill(DANGER.get().gamma_multiply(0.08))
            .stroke(Stroke::new(1.0, DANGER.get().gamma_multiply(0.35)))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t("git.conflictBanner"))
                            .size(11.0)
                            .color(MUTED.get()),
                    )
                    .wrap(),
                );
                let abort = egui::RichText::new(t("git.abortOp"))
                    .size(11.0)
                    .color(DANGER.get());
                if ui.button(abort).clicked() {
                    let ctx = ui.ctx().clone();
                    self.run(&ctx, t("git.cancelling"), None, git::abort_operation);
                }
            });
    }

    fn file_lists(&mut self, ui: &mut Ui, status: &Status) {
        if status.files.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(t("git.clean"))
                        .size(12.0)
                        .color(MUTED.get()),
                );
                if ui
                    .button(
                        egui::RichText::new(t("git.openFiles"))
                            .size(12.0)
                            .color(TEXT.get()),
                    )
                    .clicked()
                {
                    self.events.push(Event::ShowFiles);
                }
            });
            return;
        }
        let staged: Vec<File> = status
            .files
            .iter()
            .filter(|f| f.staged())
            .cloned()
            .collect();
        let changes: Vec<File> = status
            .files
            .iter()
            .filter(|f| f.unstaged())
            .cloned()
            .collect();
        ScrollArea::vertical()
            .id_salt("git-files")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if !staged.is_empty() {
                    self.group(ui, "staged", t("git.groupStaged"), &staged, true);
                    ui.add_space(6.0);
                }
                self.group(ui, "changes", t("git.groupChanges"), &changes, false);
            });
    }

    fn group(&mut self, ui: &mut Ui, key: &str, title: &str, files: &[File], staged: bool) {
        let ctx = ui.ctx().clone();
        let setting = setting(key);
        let collapsed = collapsed(key);
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        let mut right = head.right();
        if !staged && !files.is_empty() {
            if icon_button(
                ui,
                &mut right,
                head,
                t("git.stageAll"),
                icon_plus,
                ACCENT.get(),
            ) {
                let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
                self.run(&ctx, t("git.staging"), None, move |top| {
                    git::stage(top, &paths)
                });
            }
            if icon_button(
                ui,
                &mut right,
                head,
                t("git.discardAll"),
                icon_undo,
                DANGER.get(),
            ) {
                self.discard(&ctx, files);
            }
        }
        let title_rect = Rect::from_min_max(head.min, pos2(right, head.max.y));
        let response = ui.interact(title_rect, Id::unique(("git-group", key)), Sense::click());
        let color = if response.hovered() {
            TEXT.get()
        } else {
            MUTED.get()
        };
        let p = ui.painter();
        chevron(
            p,
            pos2(head.left() + 8.0, head.center().y),
            !collapsed,
            color,
        );
        let name = p.text(
            pos2(head.left() + 18.0, head.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(10.0),
            color,
        );
        p.text(
            pos2(name.right() + 8.0, head.center().y),
            Align2::LEFT_CENTER,
            files.len(),
            FontId::proportional(9.5),
            MUTED.get(),
        );
        if response.clicked() {
            storage::set(&setting, if collapsed { "0" } else { "1" });
        }
        if collapsed {
            return;
        }
        for file in files {
            self.file_row(ui, file, staged);
        }
    }

    fn file_row(&mut self, ui: &mut Ui, file: &File, staged: bool) {
        let ctx = ui.ctx().clone();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let hovered = ui.rect_contains_pointer(row);
        if hovered {
            ui.painter().rect_filled(row, 5.0, overlay(13));
        }
        let color = if staged {
            GIT_STAGED.get()
        } else {
            code_color(file.code)
        };
        let badge =
            Rect::from_center_size(pos2(row.right() - 10.0, row.center().y), vec2(14.0, 14.0));
        ui.painter()
            .rect_filled(badge, 3.0, color.gamma_multiply(0.16));
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            file.code,
            FontId::proportional(9.5),
            color,
        );
        let mut right = badge.left() - 2.0;
        let mut toggle = false;
        let mut discard = false;
        let mut open = false;
        if hovered {
            toggle = if staged {
                icon_button(
                    ui,
                    &mut right,
                    row,
                    t("git.unstageTip"),
                    icon_minus,
                    ACCENT.get(),
                )
            } else {
                icon_button(
                    ui,
                    &mut right,
                    row,
                    t("git.stageTip"),
                    icon_plus,
                    ACCENT.get(),
                )
            };
            if !staged {
                discard = icon_button(
                    ui,
                    &mut right,
                    row,
                    t("git.discard"),
                    icon_undo,
                    DANGER.get(),
                );
            }
            open = icon_button(
                ui,
                &mut right,
                row,
                t("git.openFile"),
                icon_open,
                ACCENT.get(),
            );
        }
        let name_area = Rect::from_min_max(row.min, pos2(right - 2.0, row.max.y));
        let response = ui.interact(
            name_area,
            Id::unique(("git-file", staged, &file.path)),
            Sense::click(),
        );
        let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        if let Some(source) = icons::source(name, false, false, false) {
            egui::Image::new(source).paint_at(
                ui,
                Rect::from_min_size(
                    pos2(row.left() + 6.0, row.center().y - 7.0),
                    vec2(14.0, 14.0),
                ),
            );
        }
        let painter = ui.painter_at(name_area);
        let drawn = painter.text(
            pos2(row.left() + 26.0, row.center().y),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.0),
            TEXT.get(),
        );
        painter.text(
            pos2(drawn.right() + 6.0, row.center().y),
            Align2::LEFT_CENTER,
            folder,
            FontId::proportional(10.0),
            MUTED.get(),
        );
        let Some(top) = self.top() else {
            return;
        };
        if toggle {
            let paths = vec![file.path.clone()];
            if staged {
                self.run(&ctx, t("git.unstaging"), None, move |top| {
                    git::unstage(top, &paths)
                });
            } else {
                self.run(&ctx, t("git.staging"), None, move |top| {
                    git::stage(top, &paths)
                });
            }
        } else if discard {
            self.discard(&ctx, std::slice::from_ref(file));
        } else if open {
            self.events.push(Event::OpenFile(top.join(&file.path)));
        } else if response.on_hover_text(t("git.viewChanges")).clicked() {
            // Un conflicto se resuelve en el propio archivo.
            if file.code == 'C' {
                self.events.push(Event::OpenFile(top.join(&file.path)));
            } else {
                self.open_diff(file, staged);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Commit {
    Only,
    Amend,
    Push,
    Sync,
}

/// Ni tan bajo que no se vea nada ni tan alto que tape el mensaje y el botón.
fn clamp_graph(height: f32, total: f32) -> f32 {
    height.min(total - 120.0).max(80.0).min(total - SECTION)
}

fn setting(key: &str) -> String {
    format!("tutti.git.{key}.collapsed")
}

fn collapsed(key: &str) -> bool {
    storage::get(&setting(key)).as_deref() == Some("1")
}

/// Cabecera de una sección con su flecha; `actions` es el sitio que se deja a la derecha para
/// sus botones. Devuelve la cabecera y si está abierta.
fn section(ui: &mut Ui, key: &str, title: &str, actions: f32) -> (Rect, bool) {
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), SECTION), Sense::hover());
    let area = Rect::from_min_max(head.min, pos2(head.right() - actions, head.max.y));
    let response = ui.interact(area, Id::unique(("git-section", key)), Sense::click());
    let open = !collapsed(key);
    chevron(
        ui.painter(),
        pos2(head.left() + 14.0, head.center().y),
        open,
        MUTED.get(),
    );
    // No hay fuente en negrita: se pinta dos veces con medio punto de diferencia.
    for dx in [0.0, 0.5] {
        ui.painter().text(
            pos2(head.left() + 24.0 + dx, head.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(12.0),
            TEXT.get(),
        );
    }
    if response.clicked() {
        storage::set(&setting(key), if open { "1" } else { "0" });
        ui.ctx().request_repaint();
    }
    (head, open)
}

fn icon_push(p: &Painter, c: egui::Pos2, color: Color32) {
    line(p, c, &[(0.0, 5.0), (0.0, -4.5)], color);
    line(p, c, &[(-3.5, -1.0), (0.0, -4.5), (3.5, -1.0)], color);
}

fn icon_pull(p: &Painter, c: egui::Pos2, color: Color32) {
    line(p, c, &[(0.0, -5.0), (0.0, 4.5)], color);
    line(p, c, &[(-3.5, 1.0), (0.0, 4.5), (3.5, 1.0)], color);
}

/// Botón cuadrado pequeño, colocado de derecha a izquierda.
fn icon_button(
    ui: &mut Ui,
    right: &mut f32,
    row: Rect,
    tip: &str,
    paint: fn(&Painter, egui::Pos2, Color32),
    hover: Color32,
) -> bool {
    let r = Rect::from_center_size(pos2(*right - 9.0, row.center().y), vec2(18.0, 18.0));
    *right = r.left();
    let response = ui.interact(
        r,
        ui.scope_id().with((tip, row.top() as i32)),
        Sense::click(),
    );
    let color = if response.hovered() {
        ui.painter().rect_filled(r, 4.0, ACCENT_BG.get());
        ui.painter()
            .rect_stroke(r, 4.0, Stroke::new(1.0, LINE.get()), StrokeKind::Inside);
        hover
    } else {
        MUTED.get()
    };
    paint(ui.painter(), r.center(), color);
    response.on_hover_text(tip).clicked()
}

fn line(p: &Painter, c: egui::Pos2, points: &[(f32, f32)], color: Color32) {
    p.add(egui::Shape::line(
        points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
        Stroke::new(1.3, color),
    ));
}

fn icon_plus(p: &Painter, c: egui::Pos2, color: Color32) {
    line(p, c, &[(-4.5, 0.0), (4.5, 0.0)], color);
    line(p, c, &[(0.0, -4.5), (0.0, 4.5)], color);
}

fn icon_minus(p: &Painter, c: egui::Pos2, color: Color32) {
    line(p, c, &[(-4.5, 0.0), (4.5, 0.0)], color);
}

fn icon_undo(p: &Painter, c: egui::Pos2, color: Color32) {
    line(p, c, &[(-1.5, -5.0), (-4.5, -2.0), (-1.5, 1.0)], color);
    line(
        p,
        c,
        &[
            (-4.5, -2.0),
            (2.0, -2.0),
            (4.5, 0.5),
            (4.5, 2.5),
            (2.0, 4.5),
            (-2.0, 4.5),
        ],
        color,
    );
}

fn icon_open(p: &Painter, c: egui::Pos2, color: Color32) {
    line(
        p,
        c,
        &[
            (-1.0, -3.5),
            (-4.0, -3.5),
            (-4.0, 4.0),
            (3.5, 4.0),
            (3.5, 1.0),
        ],
        color,
    );
    line(p, c, &[(1.0, -4.0), (4.0, -4.0), (4.0, -1.0)], color);
    line(p, c, &[(4.0, -4.0), (-0.5, 0.5)], color);
}

pub fn icon_branch(p: &Painter, c: egui::Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    for dot in [(-2.5, -4.5), (-2.5, 4.5), (3.0, -2.0)] {
        p.circle_stroke(c + vec2(dot.0, dot.1), 1.7, s);
    }
    line(p, c, &[(-2.5, -2.8), (-2.5, 2.8)], color);
    line(p, c, &[(3.0, -0.3), (3.0, 0.5), (-2.5, 2.0)], color);
}

/// La letra de cada archivo cambiado.
pub fn codes(status: &Status) -> HashMap<PathBuf, char> {
    let letter = |f: &File| (status.top.join(&f.path), f.code);
    status.files.iter().map(letter).collect()
}

/// Texto del color de un archivo en el explorador; las carpetas toman el de lo que contienen.
pub fn colors(status: &Status) -> HashMap<PathBuf, Color32> {
    let mut out = HashMap::new();
    // Por carpeta, las clases de cambio que hay dentro.
    let mut folders: HashMap<PathBuf, Vec<char>> = HashMap::new();
    // Las carpetas cuyo contenido cambiado está todo preparado.
    let mut pending: HashSet<PathBuf> = HashSet::new();
    for file in &status.files {
        let ready = file.staged() && file.work.is_none();
        let color = if ready {
            GIT_STAGED.get()
        } else {
            code_color(file.code)
        };
        let path = status.top.join(&file.path);
        let kind = match file.code {
            'M' | 'D' | 'C' => file.code,
            _ => 'A',
        };
        for folder in path.ancestors().skip(1) {
            if folder == status.top || !folder.starts_with(&status.top) {
                break;
            }
            folders.entry(folder.to_path_buf()).or_default().push(kind);
            if !ready {
                pending.insert(folder.to_path_buf());
            }
        }
        out.insert(path, color);
    }
    for (folder, kinds) in folders {
        // Conflicto, modificada (o mezcla), solo nuevos o solo borrados.
        let code = if kinds.contains(&'C') {
            'C'
        } else if kinds.iter().all(|k| *k == kinds[0]) {
            kinds[0]
        } else {
            'M'
        };
        // Con todo preparado, la carpeta se ve como un archivo preparado.
        let color = if pending.contains(&folder) || code == 'C' {
            code_color(code)
        } else {
            GIT_STAGED.get()
        };
        out.insert(folder, color);
    }
    out
}
