//! Git en la ventana: el estado del repositorio (leído en segundo plano), el apartado de la barra
//! lateral y lo que las demás vistas (grafo, ramas, pie, editor) le piden.

pub mod diff;
pub mod graph;
pub mod picker;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Key, Painter, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

use crate::functions::git::{self, Blame, File, Mark, Status};
use crate::functions::storage;
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::glyphs::chevron;
use crate::ui::icons;
use crate::ui::theme::{
    ACCENT, ACCENT_BG, BG, DANGER, GIT_ADDED, GIT_CONFLICT, GIT_DELETED, GIT_MODIFIED, GIT_STAGED,
    LINE, MUTED, TEXT, overlay,
};
use crate::widgets::menu;

const REFRESH: Duration = Duration::from_secs(2);
const ROW: f32 = 24.0;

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
    },
    OpenProject(PathBuf),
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
    /// Rama de la que ya se consultó el remoto al abrir el apartado.
    fetched: Option<String>,
    discarding: Option<Discard>,
}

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
            return self.notice("No hay repositorio remoto");
        }
        let (upstream, ahead, behind) = (status.has_upstream, status.ahead, status.behind);
        self.run(ctx, "Sincronizando…", None, move |top| {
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
            return self.notice("Escribe el mensaje del commit");
        }
        if !status.has_remote && matches!(mode, Commit::Push | Commit::Sync) {
            return self.notice("No hay repositorio remoto");
        }
        let upstream = status.has_upstream;
        self.run_commit(ctx, "Haciendo commit…", move |top| {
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
                "preparado",
                git::show(&top, "HEAD", &file.path),
                git::show(&top, "", &file.path),
            )
        } else {
            let before = git::show(&top, "", &file.path);
            let after = std::fs::read(&path)
                .ok()
                .map(|b| String::from_utf8_lossy(&b).into_owned());
            ("sin preparar", before, after)
        };
        self.events.push(Event::OpenDiff {
            path,
            label: label.into(),
            before: before.unwrap_or_default(),
            after: after.unwrap_or_default(),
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
            [one] if one.untracked() => format!(
                "«{}» es un archivo nuevo: se moverá a la papelera.",
                one.path
            ),
            [one] => format!(
                "«{}» volverá a como estaba antes de tus cambios. No se puede deshacer.",
                one.path
            ),
            _ => {
                let mut text = format!(
                    "Se descartarán los cambios de {} archivos. No se puede deshacer.",
                    files.len()
                );
                if !fresh.is_empty() {
                    text += &format!(
                        " {} de ellos son archivos nuevos y irán a la papelera.",
                        fresh.len()
                    );
                }
                text
            }
        };
        let question = Confirm::new(text, "Descartar cambios")
            .title("¿Descartar los cambios?")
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
                "Descartando…",
                Some("Cambios descartados"),
                move |top| git::discard(top, &tracked, &fresh),
            );
        }
    }

    /// El apartado «Git» de la barra lateral.
    pub fn panel(&mut self, ui: &mut Ui) {
        let Some(status) = self.status.clone() else {
            let text = if self.root.is_none() {
                "Abre un proyecto primero"
            } else if self.loaded {
                "Esta carpeta no es un repositorio git"
            } else {
                "Leyendo…"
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
            self.run(&ctx, "Consultando el remoto…", None, git::fetch);
        }

        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(6, 6))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                self.branch_card(ui, &status);
                self.commit_box(ui, &status);
                if !status.has_remote {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("No hay repositorio remoto")
                                .size(10.0)
                                .color(MUTED.get()),
                        );
                    });
                }
                if status.files.iter().any(|f| f.code == 'C') {
                    self.conflict_banner(ui);
                }
                self.file_lists(ui, &status);
            });
    }

    fn branch_card(&mut self, ui: &mut Ui, status: &Status) {
        let (card, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
        let p = ui.painter();
        p.rect_filled(card, 8.0, overlay(if response.hovered() { 18 } else { 10 }));
        icon_branch(p, pos2(card.left() + 13.0, card.center().y), ACCENT.get());
        // Las píldoras van de derecha a izquierda; el nombre ocupa lo que queda.
        let mut right = card.right() - 6.0;
        let mut pill = |text: String, fill: Color32, color: Color32| {
            let g = p.layout_no_wrap(text, FontId::proportional(10.0), color);
            let r = Rect::from_min_max(
                pos2(right - g.size().x - 10.0, card.center().y - 8.0),
                pos2(right, card.center().y + 8.0),
            );
            p.rect_filled(r, 8.0, fill);
            p.galley(r.center() - g.size() / 2.0, g, color);
            right = r.left() - 4.0;
        };
        pill(
            status.files.len().to_string(),
            ACCENT.get().gamma_multiply(0.18),
            ACCENT.get(),
        );
        if status.has_upstream && status.ahead > 0 {
            pill(format!("↑{}", status.ahead), overlay(20), MUTED.get());
        }
        if status.has_upstream && status.behind > 0 {
            pill(format!("↓{}", status.behind), overlay(20), MUTED.get());
        }
        let clip = Rect::from_min_max(
            pos2(card.left() + 24.0, card.top()),
            pos2(right, card.max.y),
        );
        ui.painter_at(clip).text(
            pos2(clip.left(), card.center().y),
            Align2::LEFT_CENTER,
            &status.branch,
            FontId::proportional(12.0),
            TEXT.get(),
        );
        if response.on_hover_text("Cambiar de rama").clicked() {
            self.events.push(Event::ShowBranches);
        }
    }

    /// El mensaje y, debajo, el botón único (Commit, Pull o Push según toque) con sus variantes.
    fn commit_box(&mut self, ui: &mut Ui, status: &Status) {
        let ctx = ui.ctx().clone();
        let id = Id::unique("git-message");
        // Enter confirma; Mayús+Enter salta de línea. Se consume antes de que la caja lo vea.
        let enter = ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        egui::Frame::NONE
            .fill(overlay(10))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ScrollArea::vertical()
                    .id_salt("git-message-scroll")
                    .max_height(72.0)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut self.message)
                                .id(id)
                                .hint_text("Mensaje de commit")
                                .font(FontId::proportional(12.0))
                                .text_color(TEXT.get())
                                .frame(
                                    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 6)),
                                )
                                .desired_rows(1)
                                .desired_width(f32::INFINITY),
                        );
                    });

                let written = !self.message.trim().is_empty();
                let can_push =
                    status.ahead > 0 || (!status.has_upstream && status.files.is_empty());
                let (label, ready, hint) = if !status.has_remote {
                    (
                        "Commit".to_owned(),
                        written,
                        "Sin remoto: solo se puede hacer commit",
                    )
                } else if written {
                    (
                        "Commit".to_owned(),
                        true,
                        "Hace el commit; después podrás subirlo con Push",
                    )
                } else if status.has_upstream && status.behind > 0 {
                    (
                        format!("Pull {}", status.behind),
                        true,
                        "Faltan commits del remoto",
                    )
                } else if can_push {
                    let count = if status.ahead > 0 {
                        format!("Push {}", status.ahead)
                    } else {
                        "Push".into()
                    };
                    (count, true, "Sube los commits pendientes")
                } else {
                    (
                        "Commit".to_owned(),
                        false,
                        "Escribe un mensaje para hacer commit",
                    )
                };
                let busy = self.busy();

                let (row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                let (main, more) = row.split_left_right_at_x(row.right() - 24.0);
                let main_response = ui.interact(main, Id::unique("git-main"), Sense::click());
                let more_response = ui.interact(more, Id::unique("git-more"), Sense::click());
                let fill = if ready { ACCENT.get() } else { overlay(18) };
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
                p.text(
                    main.center(),
                    Align2::CENTER_CENTER,
                    busy.unwrap_or(&label),
                    FontId::proportional(11.5),
                    color,
                );
                chevron(p, more.center(), true, color);

                if busy.is_none() && (main_response.on_hover_text(hint).clicked() || enter) {
                    if written {
                        self.commit(&ctx, Commit::Only);
                    } else if !status.has_remote {
                        self.notice("No hay repositorio remoto");
                    } else if status.has_upstream && status.behind > 0 {
                        self.run(&ctx, "Trayendo…", None, git::pull);
                    } else if can_push {
                        self.run(&ctx, "Subiendo…", None, git::push);
                    } else {
                        self.notice("Escribe el mensaje del commit");
                    }
                }
                egui::Popup::menu(&more_response.on_hover_text("Más opciones de confirmación"))
                    .show(|ui| {
                        ui.set_width(230.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (text, mode) in [
                            ("Confirmar", Commit::Only),
                            ("Confirmar (modificar el último)", Commit::Amend),
                            ("Confirmar y subir", Commit::Push),
                            ("Confirmar y sincronizar", Commit::Sync),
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
                        egui::RichText::new(
                            "Hay una operación con conflictos: abre cada archivo marcado con C y elige una versión; luego prepáralos y haz commit.",
                        )
                        .size(11.0)
                        .color(MUTED.get()),
                    )
                    .wrap(),
                );
                let abort = egui::RichText::new("Cancelar la operación")
                    .size(11.0)
                    .color(DANGER.get());
                if ui.button(abort).clicked() {
                    let ctx = ui.ctx().clone();
                    self.run(&ctx, "Cancelando…", None, git::abort_operation);
                }
            });
    }

    fn file_lists(&mut self, ui: &mut Ui, status: &Status) {
        if status.files.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Todo al día: no hay cambios")
                        .size(12.0)
                        .color(MUTED.get()),
                );
                if ui
                    .button(
                        egui::RichText::new("Abrir archivos")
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
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if !staged.is_empty() {
                    self.group(ui, "staged", "PREPARADOS", &staged, true);
                    ui.add_space(6.0);
                }
                self.group(ui, "changes", "CAMBIOS", &changes, false);
            });
    }

    fn group(&mut self, ui: &mut Ui, key: &str, title: &str, files: &[File], staged: bool) {
        let ctx = ui.ctx().clone();
        let setting = format!("tutti.git.{key}.collapsed");
        let collapsed = storage::get(&setting).as_deref() == Some("1");
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        let mut right = head.right();
        if !staged && !files.is_empty() {
            if icon_button(
                ui,
                &mut right,
                head,
                "Preparar todo",
                icon_plus,
                ACCENT.get(),
            ) {
                let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
                self.run(&ctx, "Preparando…", None, move |top| {
                    git::stage(top, &paths)
                });
            }
            if icon_button(
                ui,
                &mut right,
                head,
                "Descartar todos los cambios",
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
                    "Quitar de lo preparado",
                    icon_minus,
                    ACCENT.get(),
                )
            } else {
                icon_button(ui, &mut right, row, "Preparar", icon_plus, ACCENT.get())
            };
            if !staged {
                discard = icon_button(
                    ui,
                    &mut right,
                    row,
                    "Descartar cambios",
                    icon_undo,
                    DANGER.get(),
                );
            }
            open = icon_button(
                ui,
                &mut right,
                row,
                "Abrir el archivo",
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
                self.run(&ctx, "Quitando…", None, move |top| {
                    git::unstage(top, &paths)
                });
            } else {
                self.run(&ctx, "Preparando…", None, move |top| {
                    git::stage(top, &paths)
                });
            }
        } else if discard {
            self.discard(&ctx, std::slice::from_ref(file));
        } else if open {
            self.events.push(Event::OpenFile(top.join(&file.path)));
        } else if response.on_hover_text("Ver cambios").clicked() {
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
    for file in &status.files {
        let color = if file.staged() && file.work.is_none() {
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
        out.insert(folder, code_color(code));
    }
    out
}
