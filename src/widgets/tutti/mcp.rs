//! Sección «Servidores MCP» (la vista compacta del original): agrupados por dónde están guardados, con
//! «Probar», un interruptor y un menú; más los diálogos de detalles, añadir/editar y quitar.
//! Las CLI de los agentes y las pruebas tardan: van en hilos.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Context, FontId, Margin, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    pos2, vec2,
};

use super::parts::{
    self, dashed_button, elided, icon, icon_button, label, note, paint_icon, switch,
};
use crate::functions::mcp::manage::{self, Sync};
use crate::functions::mcp::probe::{Probe, probe};
use crate::functions::mcp::{
    self, Agent, Scope, Server, Spec, is_secret, mask, parse_pairs, quote_arg, split_args,
};
use crate::ui::dialog::{self, Kind};
use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, LINE, MUTED, OK, TEXT, WARNING, overlay};
use crate::ui::{input, theme};
use crate::widgets::menu;

const REFRESH: Duration = Duration::from_secs(5);
/// El orden de los grupos: lo del proyecto antes que lo de todos.
const SCOPE_ORDER: [Scope; 3] = [Scope::Shared, Scope::Project, Scope::Global];

type Failures = Vec<String>;
/// Lo que se manda a un hilo desde el diálogo de detalles.
type Work = Box<dyn FnOnce(Option<&Path>) -> Failures + Send>;

/// Un trabajo en marcha (añadir, quitar, apagar…).
struct Job {
    result: Receiver<Failures>,
    /// El servidor al que afecta (su interruptor se apaga mientras).
    name: String,
    /// Viene del diálogo de añadir o editar: los fallos se quedan en él.
    form: bool,
}

enum Probing {
    Running(Receiver<Probe>),
    Done(Probe),
}

struct AddForm {
    /// El grupo que se edita; vacío al añadir.
    editing: Vec<Server>,
    remote: bool,
    name: String,
    url: String,
    sse: bool,
    headers: String,
    command: String,
    args: String,
    env: String,
    agents: Vec<Agent>,
    in_project: bool,
    error: String,
}

impl AddForm {
    fn new(installed: &[Agent]) -> Self {
        Self {
            editing: Vec::new(),
            remote: true,
            name: String::new(),
            url: String::new(),
            sse: false,
            headers: String::new(),
            command: String::new(),
            args: String::new(),
            env: String::new(),
            agents: installed.to_vec(),
            in_project: false,
            error: String::new(),
        }
    }

    fn edit(group: Vec<Server>, project: Option<&Path>) -> Self {
        let base = group.iter().find(|s| !s.disabled).unwrap_or(&group[0]);
        let spec = manage::spec_of(base, project);
        let join = |m: &std::collections::BTreeMap<String, String>, sep: &str| {
            m.iter()
                .map(|(k, v)| format!("{k}{sep}{v}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        Self {
            remote: spec.remote,
            name: base.name.clone(),
            url: spec.url,
            sse: spec.sse,
            headers: join(&spec.headers, ": "),
            command: spec.command,
            args: spec
                .args
                .iter()
                .map(|a| quote_arg(a))
                .collect::<Vec<_>>()
                .join(" "),
            env: join(&spec.env, "="),
            editing: group,
            ..Self::new(&[])
        }
    }

    fn spec(&self) -> Spec {
        let mut spec = Spec {
            name: self.name.trim().to_owned(),
            remote: self.remote,
            ..Spec::default()
        };
        if self.remote {
            spec.url = self.url.trim().to_owned();
            spec.sse = self.sse;
            spec.headers = parse_pairs(&self.headers, &[": ", ":"]);
        } else {
            spec.command = self.command.trim().to_owned();
            spec.args = split_args(&self.args);
            spec.env = parse_pairs(&self.env, &["="]);
        }
        spec
    }
}

enum Open {
    Details { key: String, reveal: bool },
    Form(Box<AddForm>),
    Remove(Vec<Server>),
}

enum Action {
    Details(String),
    Edit(Vec<Server>),
    Remove(Vec<Server>),
    Add,
    Toggle(Vec<Server>),
    Probe(Vec<Server>),
}

#[derive(Default)]
pub struct McpPanel {
    project: Option<PathBuf>,
    servers: Vec<Server>,
    installed: Vec<Agent>,
    loaded: Option<Instant>,
    closed: HashSet<&'static str>,
    probes: HashMap<String, Probing>,
    job: Option<Job>,
    open: Option<Open>,
    pub notices: Vec<(bool, String)>,
}

fn key_of(group: &[Server]) -> String {
    group[0].name.to_lowercase()
}

fn spawn<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(work());
        ctx.request_repaint();
    });
    rx
}

/// Ruta corta del archivo donde está guardado.
fn file_of(server: &Server, project: Option<&Path>) -> String {
    if server.disabled {
        return "desactivado".to_owned();
    }
    project
        .and_then(|p| server.source.strip_prefix(p).ok())
        .map(|rel| rel.display().to_string())
        .or_else(|| {
            server
                .source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// Opción de un grupo de botones (clase de servidor, agentes, dónde).
fn choice(ui: &mut Ui, text: &str, on: bool, enabled: bool) -> bool {
    let color = if on { ACCENT.get() } else { MUTED.get() };
    let color = if enabled {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(12.0), color);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(g.size() + vec2(24.0, 12.0), sense);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, text.to_owned())
    });
    let fill = if on {
        ACCENT.get().gamma_multiply(0.2)
    } else if enabled && response.hovered() {
        overlay(22)
    } else {
        overlay(13)
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, color);
    enabled && response.clicked()
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(10.0).strong().color(MUTED.get()));
}

fn multiline(ui: &mut Ui, value: &mut String, hint: &str) {
    ui.add(
        input::styled(TextEdit::multiline(value).desired_rows(3), hint)
            .desired_width(f32::INFINITY),
    );
}

impl McpPanel {
    pub fn set_project(&mut self, project: Option<&Path>) {
        if self.project.as_deref() != project {
            *self = Self {
                project: project.map(Path::to_path_buf),
                ..Self::default()
            };
        }
    }

    fn reload(&mut self) {
        self.servers = mcp::list(self.project.as_deref());
        self.installed = Agent::ALL
            .into_iter()
            .filter(|&a| mcp::installed(a))
            .collect();
        self.loaded = Some(Instant::now());
    }

    fn groups(&self) -> Vec<Vec<Server>> {
        mcp::groups(self.servers.clone(), &self.installed)
    }

    /// Recoge lo que hayan terminado los hilos.
    fn poll(&mut self) {
        for probing in self.probes.values_mut() {
            if let Probing::Running(rx) = probing
                && let Ok(result) = rx.try_recv()
            {
                *probing = Probing::Done(result);
            }
        }
        let Some(job) = &self.job else { return };
        let Ok(failures) = job.result.try_recv() else {
            return;
        };
        let form = job.form;
        self.job = None;
        self.reload();
        match (&mut self.open, form) {
            (Some(Open::Form(f)), true) if !failures.is_empty() => f.error = failures.join("\n"),
            (open, true) => *open = None,
            _ => {
                for failure in failures {
                    self.notices.push((true, failure));
                }
            }
        }
    }

    fn start(
        &mut self,
        ctx: &Context,
        name: String,
        form: bool,
        work: impl FnOnce(Option<&Path>) -> Failures + Send + 'static,
    ) {
        if self.job.is_some() {
            return;
        }
        let project = self.project.clone();
        self.job = Some(Job {
            result: spawn(ctx, move || work(project.as_deref())),
            name,
            form,
        });
    }

    fn start_probe(&mut self, ctx: &Context, group: &[Server]) {
        let server = group.iter().find(|s| !s.disabled).unwrap_or(&group[0]);
        let spec = manage::spec_of(server, self.project.as_deref());
        let cwd = self.project.clone();
        let rx = spawn(ctx, move || probe(&spec, cwd.as_deref()));
        self.probes.insert(key_of(group), Probing::Running(rx));
    }

    /// Apagado si lo está en todos sus agentes; al cambiarlo se aplica a todos.
    fn toggle(&mut self, ctx: &Context, group: Vec<Server>) {
        let on = !group.iter().all(|s| s.disabled);
        let name = key_of(&group);
        self.start(ctx, name, false, move |project| {
            for server in group.iter().filter(|s| s.disabled != on) {
                let done = if on {
                    manage::disable(server, project)
                } else {
                    manage::enable(server, project)
                };
                if let Err(e) = done {
                    return vec![e];
                }
            }
            Vec::new()
        });
    }

    /// El «+» de la cabecera.
    pub fn add(&mut self) {
        self.reload();
        if !self.installed.is_empty() {
            self.open = Some(Open::Form(Box::new(AddForm::new(&self.installed))));
        }
    }

    pub fn body(&mut self, ui: &mut Ui) {
        self.poll();
        if self.loaded.is_none_or(|t| t.elapsed() > REFRESH) {
            self.reload();
        }
        if self.installed.is_empty() {
            note(
                ui,
                "Ninguno de tus agentes instalados admite MCP desde aquí",
                MUTED.get(),
            );
            return;
        }
        let groups = self.groups();
        if groups.is_empty() {
            if dashed_button(ui, "Añadir un servidor MCP", true, true, "") {
                self.add();
            }
            return;
        }
        let mut action = None;
        for scope in SCOPE_ORDER {
            let list: Vec<&Vec<Server>> = groups.iter().filter(|g| g[0].scope == scope).collect();
            if list.is_empty() {
                continue;
            }
            let open = !self.closed.contains(scope.id());
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
            let cy = rect.center().y;
            chevron(
                ui.painter(),
                pos2(rect.left() + 18.0, cy),
                open,
                MUTED.get(),
            );
            let count = ui.painter().layout_no_wrap(
                list.len().to_string(),
                FontId::proportional(10.0),
                MUTED.get(),
            );
            let x = rect.left() + 28.0;
            let room = rect.right() - x - count.size().x - 48.0;
            let g = elided(ui, scope.label(), 12.5, TEXT.get(), room);
            let width = label(ui, x, cy, g, true);
            let pill = egui::Rect::from_min_size(
                pos2(x + width + 6.0, cy - 8.0),
                vec2(count.size().x + 12.0, 16.0),
            );
            ui.painter().rect_filled(pill, 8.0, overlay(20));
            ui.painter()
                .galley(pill.center() - count.size() / 2.0, count, MUTED.get());
            if icon_button(
                ui,
                pos2(rect.right() - 14.0, cy),
                ("mcp-add", scope.id()),
                icon!("add"),
                "Añadir un servidor MCP",
                true,
            )
            .clicked()
            {
                action = Some(Action::Add);
            } else if response.clicked() && !self.closed.remove(scope.id()) {
                self.closed.insert(scope.id());
            }
            if !open {
                continue;
            }
            for group in list {
                self.server_row(ui, group, &mut action);
            }
        }
        match action {
            None => {}
            Some(Action::Add) => self.add(),
            Some(Action::Details(key)) => self.open = Some(Open::Details { key, reveal: false }),
            Some(Action::Edit(group)) => {
                let form = AddForm::edit(group, self.project.as_deref());
                self.open = Some(Open::Form(Box::new(form)));
            }
            Some(Action::Remove(group)) => self.open = Some(Open::Remove(group)),
            Some(Action::Toggle(group)) => self.toggle(ui.ctx(), group),
            Some(Action::Probe(group)) => self.start_probe(ui.ctx(), &group),
        }
    }

    fn server_row(&self, ui: &mut Ui, group: &[Server], action: &mut Option<Action>) {
        let key = key_of(group);
        let first = &group[0];
        let on = !group.iter().all(|s| s.disabled);
        let (rect, response, _) = parts::row(ui, 40.0);
        let cy = rect.center().y;
        let mut right = rect.right() - 4.0;

        // Menú «…».
        let more = icon_button(
            ui,
            pos2(right - 10.0, cy),
            ("mcp-more", &key),
            icon!("more"),
            "Más acciones",
            true,
        );
        egui::Popup::menu(&more).show(|ui| {
            ui.set_width(150.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            if menu::icon_item(ui, icon!("settings"), "Ver detalles").clicked() {
                *action = Some(Action::Details(key.clone()));
            }
            if menu::icon_item(ui, icon!("edit"), "Editar").clicked() {
                *action = Some(Action::Edit(group.to_vec()));
            }
            if menu::danger_item(ui, icon!("delete"), "Quitar").clicked() {
                *action = Some(Action::Remove(group.to_vec()));
            }
        });
        right -= 22.0;

        let busy = self.job.as_ref().is_some_and(|j| j.name == key);
        let tip = if on { "Apagar" } else { "Encender" };
        if switch(ui, pos2(right - 14.0, cy), ("mcp-switch", &key), on, tip) && !busy {
            *action = Some(Action::Toggle(group.to_vec()));
        }
        right -= 32.0;

        match self.probes.get(&key) {
            Some(Probing::Done(result)) => {
                let (source, color) = if result.ok {
                    (icon!("check_circle"), OK.get())
                } else {
                    (icon!("error"), DANGER.get())
                };
                let center = pos2(right - 8.0, cy);
                paint_icon(ui, source, center, 15.0, color);
                let r = egui::Rect::from_center_size(center, vec2(16.0, 16.0));
                ui.interact(r, ui.scope_id().with(("mcp-result", &key)), Sense::hover())
                    .on_hover_text(&result.message);
                right -= 20.0;
            }
            _ => right -= 4.0,
        }

        let running = matches!(self.probes.get(&key), Some(Probing::Running(_)));
        let button =
            egui::Rect::from_min_max(pos2(right - 50.0, cy - 11.0), pos2(right, cy + 11.0));
        let enabled = on && !running;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let test = ui.interact(button, ui.scope_id().with(("mcp-probe", &key)), sense);
        let fill = if enabled && test.hovered() {
            ACCENT_BG.get()
        } else {
            overlay(10)
        };
        ui.painter().rect_filled(button, 6.0, fill);
        ui.painter().rect_stroke(
            button,
            6.0,
            Stroke::new(1.0, LINE.get()),
            StrokeKind::Inside,
        );
        ui.painter().text(
            button.center(),
            egui::Align2::CENTER_CENTER,
            if running { "…" } else { "Probar" },
            FontId::proportional(11.5),
            if enabled {
                TEXT.get()
            } else {
                TEXT.get().gamma_multiply(0.4)
            },
        );
        if enabled && test.clicked() {
            *action = Some(Action::Probe(group.to_vec()));
        }
        right = button.left() - 6.0;

        let x = rect.left() + 28.0;
        let dim = |c: egui::Color32| if on { c } else { c.gamma_multiply(0.55) };
        let g = elided(ui, &first.name, 12.5, dim(TEXT.get()), right - x);
        label(ui, x, rect.top() + 12.0, g, true);
        let g = elided(
            ui,
            &file_of(first, self.project.as_deref()),
            11.0,
            dim(MUTED.get()),
            right - x,
        );
        label(ui, x, rect.top() + 29.0, g, false);
        if response.on_hover_text("Ver detalles").clicked() {
            *action = Some(Action::Details(key));
        }
    }

    /// Los diálogos, que se ven aunque la sección esté plegada.
    pub fn dialogs(&mut self, ctx: &Context) {
        self.poll();
        let Some(open) = self.open.take() else {
            return;
        };
        self.open = match open {
            Open::Details { key, reveal } => self.details(ctx, key, reveal),
            Open::Form(mut form) => {
                let close = self.form_dialog(ctx, &mut form);
                (!close).then_some(Open::Form(form))
            }
            Open::Remove(group) => self.remove_dialog(ctx, group),
        };
    }

    fn remove_dialog(&mut self, ctx: &Context, group: Vec<Server>) -> Option<Open> {
        let targets = manage::remove_targets(&group);
        let mut agents: Vec<&str> = targets.iter().map(|s| s.agent.name()).collect();
        agents.dedup();
        let (mut accept, mut cancel) = (false, false);
        let closed = dialog::show(
            ctx,
            "mcp-remove",
            400.0,
            Some("¿Quitar este servidor?"),
            |ui| {
                let message = format!("«{}» se quitará de: {}.", group[0].name, agents.join(", "));
                dialog::text(ui, message);
                if group.iter().any(manage::is_source) {
                    dialog::text(
                        ui,
                        "Se quita de .mcp.json, y Antigravity y Codex lo pierden con él.",
                    );
                }
                dialog::actions(ui, |ui| {
                    accept = dialog::button(ui, "Quitar", Kind::Danger, true).clicked();
                    cancel = dialog::button(ui, "Cancelar", Kind::Ghost, true).clicked();
                });
            },
        );
        if accept {
            let name = key_of(&group);
            self.probes.remove(&name);
            self.start(ctx, name, false, move |project| {
                targets
                    .iter()
                    .filter_map(|s| manage::delete(s, project).err())
                    .map(|e| format!("No se pudo quitar: {e}"))
                    .collect()
            });
            return None;
        }
        (!cancel && !closed).then_some(Open::Remove(group))
    }

    /// Devuelve si hay que cerrar el diálogo de añadir o editar.
    fn form_dialog(&mut self, ctx: &Context, form: &mut AddForm) -> bool {
        let busy = self.job.as_ref().is_some_and(|j| j.form);
        let editing = !form.editing.is_empty();
        let title = if editing {
            "Editar servidor MCP"
        } else {
            "Añadir servidor MCP"
        };
        let has_project = self.project.is_some();
        let installed = self.installed.clone();
        let height = (ctx.content_rect().height() * 0.68).max(200.0);
        let (mut submit, mut cancel) = (false, false);
        let closed = dialog::show(ctx, "mcp-form", 520.0, Some(title), |ui| {
            ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                    ui.horizontal(|ui| {
                        if choice(ui, "Remoto (URL)", form.remote, true) {
                            form.remote = true;
                        }
                        if choice(ui, "Local (comando)", !form.remote, true) {
                            form.remote = false;
                        }
                    });
                    ui.add_enabled(
                        !editing,
                        input::single(&mut form.name, "Nombre (letras, números, - y _)")
                            .desired_width(f32::INFINITY),
                    );
                    if form.remote {
                        ui.horizontal(|ui| {
                            let width = ui.available_width() - 130.0;
                            ui.add(
                                input::single(&mut form.url, "https://server.example.com/mcp")
                                    .desired_width(width),
                            );
                            if choice(ui, "HTTP", !form.sse, true) {
                                form.sse = false;
                            }
                            if choice(ui, "SSE", form.sse, true) {
                                form.sse = true;
                            }
                        });
                        multiline(
                            ui,
                            &mut form.headers,
                            "Cabeceras (una por línea)\nAuthorization: Bearer …",
                        );
                    } else {
                        for (value, hint) in [
                            (&mut form.command, "Comando (npx, uvx, node…)"),
                            (&mut form.args, "Argumentos: -y @scope/paquete --flag"),
                        ] {
                            ui.add(input::single(value, hint).desired_width(f32::INFINITY));
                        }
                        multiline(
                            ui,
                            &mut form.env,
                            "Variables de entorno (una por línea)\nCLAVE=valor",
                        );
                    }
                    if editing {
                        let mut names: Vec<&str> = manage::edit_targets(&form.editing)
                            .iter()
                            .map(|s| s.agent.name())
                            .collect();
                        names.dedup();
                        dialog::text(
                            ui,
                            format!(
                                "Se cambia en: {}. El nombre no se puede cambiar.",
                                names.join(", ")
                            ),
                        );
                    } else {
                        if !form.in_project {
                            caption(ui, "AGENTES");
                            ui.horizontal_wrapped(|ui| {
                                for &agent in &installed {
                                    let on = form.agents.contains(&agent);
                                    if choice(ui, agent.name(), on, true) {
                                        if on {
                                            form.agents.retain(|&a| a != agent);
                                        } else {
                                            form.agents.push(agent);
                                        }
                                    }
                                }
                            });
                        }
                        caption(ui, "DÓNDE");
                        ui.horizontal(|ui| {
                            if choice(ui, Scope::Global.label(), !form.in_project, true) {
                                form.in_project = false;
                            }
                            if choice(ui, Scope::Project.label(), form.in_project, has_project) {
                                form.in_project = true;
                            }
                        });
                        if form.in_project {
                            dialog::text(
                                ui,
                                "Se guarda solo en .mcp.json del proyecto. Antigravity y Codex lo reciben solos; Gemini CLI, Qwen Code y Cursor Agent, con «Añadir a…» en sus detalles.",
                            );
                        }
                    }
                    if !form.error.is_empty() {
                        ui.label(RichText::new(&form.error).size(11.0).color(DANGER.get()));
                    }
                });
            dialog::actions(ui, |ui| {
                let text = match (busy, editing) {
                    (true, _) => "Añadiendo…",
                    (false, true) => "Guardar",
                    (false, false) => "Añadir",
                };
                submit = dialog::button(ui, text, Kind::Primary, !busy).clicked();
                cancel = dialog::button(ui, "Cancelar", Kind::Ghost, true).clicked();
            });
        });
        if submit {
            self.submit(ctx, form);
        }
        cancel || (closed && !busy)
    }

    fn submit(&mut self, ctx: &Context, form: &mut AddForm) {
        let spec = form.spec();
        form.error.clear();
        if let Err(e) = manage::validate(&spec) {
            form.error = e;
            return;
        }
        let name = spec.name.to_lowercase();
        if !form.editing.is_empty() {
            let targets = manage::edit_targets(&form.editing);
            self.start(ctx, name, true, move |project| {
                targets
                    .iter()
                    .filter_map(|s| {
                        let e = manage::update(s, &spec, project).err()?;
                        Some(format!("{}: {e}", s.agent.name()))
                    })
                    .collect()
            });
            return;
        }
        // En el proyecto solo se escribe `.mcp.json` (la fuente).
        let (agents, scope) = if form.in_project {
            (vec![Agent::Claude], Scope::Shared)
        } else {
            (form.agents.clone(), Scope::Global)
        };
        if agents.is_empty() {
            form.error = "Elige al menos un agente".to_owned();
            return;
        }
        self.start(ctx, name, true, move |project| {
            agents
                .iter()
                .filter_map(|&a| {
                    let e = manage::add(a, &spec, scope, project).err()?;
                    Some(format!("{}: {e}", a.name()))
                })
                .collect()
        });
    }

    fn details(&mut self, ctx: &Context, key: String, mut reveal: bool) -> Option<Open> {
        let group = self.groups().into_iter().find(|g| key_of(g) == key)?;
        let server = group[0].clone();
        let project = self.project.clone();
        let spec = manage::spec_of(&server, project.as_deref());
        let source = group.iter().find(|s| manage::is_source(s)).cloned();
        let followed = source
            .as_ref()
            .map(|s| manage::follow(s, &self.servers, &self.installed))
            .unwrap_or_default();
        let busy = self.job.is_some();
        let height = (ctx.content_rect().height() * 0.6).max(200.0);
        let mut next = None;
        let mut run: Option<Work> = None;
        let mut test = false;

        let closed = dialog::show(ctx, "mcp-details", 500.0, Some(&server.name), |ui| {
            ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 10.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut tags: Vec<&str> = group.iter().map(|s| s.scope.label()).collect();
                        tags.sort_unstable();
                        tags.dedup();
                        tags.push(if server.remote {
                            "Remoto (HTTP)"
                        } else {
                            "Local (stdio)"
                        });
                        for tag in tags {
                            egui::Frame::NONE
                                .fill(ACCENT.get().gamma_multiply(0.15))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(10, 2))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(tag).size(10.0).color(ACCENT.get()));
                                });
                        }
                    });
                    let running = matches!(self.probes.get(&key), Some(Probing::Running(_)));
                    ui.horizontal(|ui| {
                        let text = if running { "Probando…" } else { "Probar" };
                        test = dialog::button(ui, text, Kind::Ghost, !running).clicked();
                        if dialog::button(ui, "Editar", Kind::Ghost, true).clicked() {
                            next = Some(Open::Form(Box::new(AddForm::edit(
                                group.clone(),
                                project.as_deref(),
                            ))));
                        }
                        if dialog::button(ui, "Quitar", Kind::Danger, true).clicked() {
                            next = Some(Open::Remove(group.clone()));
                        }
                    });
                    if let Some(Probing::Done(result)) = self.probes.get(&key) {
                        let color = if result.ok {
                            ACCENT.get()
                        } else {
                            DANGER.get()
                        };
                        egui::Frame::NONE
                            .fill(color.gamma_multiply(0.1))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(format!("{} · {} ms", result.message, result.ms))
                                        .size(11.0)
                                        .strong()
                                        .color(color),
                                );
                                for tool in &result.tools {
                                    let about = if tool.description.is_empty() {
                                        tool.name.clone()
                                    } else {
                                        format!("{} · {}", tool.name, tool.description)
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(about).size(11.0).color(TEXT.get()),
                                        )
                                        .truncate()
                                        .selectable(true),
                                    );
                                }
                            });
                    }
                    let field = |ui: &mut Ui, name: &str, value: &str, shown: &str| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(name).size(10.0).color(MUTED.get()));
                            ui.add(
                                egui::Label::new(RichText::new(shown).size(12.0).color(TEXT.get()))
                                    .wrap()
                                    .selectable(true),
                            );
                            if !value.is_empty() && ui.small_button("Copiar").clicked() {
                                ui.ctx().copy_text(value.to_owned());
                            }
                        });
                    };
                    let target = server.target.as_str();
                    let target_label = if server.remote { "URL" } else { "Comando" };
                    field(ui, target_label, target, target);
                    for (name, map) in [
                        ("Cabeceras", &spec.headers),
                        ("Variables de entorno", &spec.env),
                    ] {
                        if map.is_empty() {
                            continue;
                        }
                        let shown = map
                            .iter()
                            .map(|(k, v)| format!("{k}: {}", mask(k, v, reveal)))
                            .collect::<Vec<_>>()
                            .join("\n");
                        field(ui, name, "", &shown);
                    }
                    let mut files: Vec<String> = group
                        .iter()
                        .filter(|s| !s.source.as_os_str().is_empty())
                        .map(|s| s.source.display().to_string())
                        .collect();
                    files.sort();
                    files.dedup();
                    let files = files.join("\n");
                    field(ui, "Guardado en", &files, &files);

                    caption(ui, "APLICADO EN");
                    ui.horizontal_wrapped(|ui| {
                        // Los que siguen `.mcp.json` van con su estado; el resto, una ficha por copia.
                        let copies = group.iter().filter(|x| {
                            source.is_none()
                                || manage::is_source(x)
                                || x.scope == Scope::Global
                                || !followed.iter().any(|f| f.0 == x.agent)
                        });
                        for x in copies {
                            let mark = if x.disabled {
                                MUTED.get()
                            } else {
                                ACCENT.get()
                            };
                            agent_chip(ui, x.agent.name(), mark, |ui| {
                                let tip = if x.disabled { "Activar" } else { "Desactivar" };
                                if chip_icon(
                                    ui,
                                    ("power", x.agent.id(), x.scope.id()),
                                    icon!("power"),
                                    tip,
                                    !busy,
                                ) {
                                    let x = x.clone();
                                    run = Some(Box::new(move |p| {
                                        let done = if x.disabled {
                                            manage::enable(&x, p)
                                        } else {
                                            manage::disable(&x, p)
                                        };
                                        done.err().into_iter().collect()
                                    }));
                                }
                            });
                        }
                        for &(agent, state) in &followed {
                            let (mark, about) = match state {
                                Sync::Ok => (ACCENT.get(), "Sigue .mcp.json"),
                                Sync::Launch => {
                                    (MUTED.get(), "Aún no se le pasa al abrirlo desde Tutti")
                                }
                                Sync::Missing => (WARNING.get(), "No lo tiene"),
                                Sync::Differs => (WARNING.get(), "Su copia es distinta"),
                                Sync::Disabled => (MUTED.get(), "Desactivado"),
                                Sync::Unsupported => (WARNING.get(), "No admite cabeceras"),
                            };
                            let entry = group
                                .iter()
                                .find(|x| x.agent == agent && x.scope != Scope::Global);
                            let from = source.as_ref();
                            agent_chip(ui, agent.name(), mark, |ui| {
                                if state == Sync::Missing
                                    && chip_icon(
                                        ui,
                                        ("add", agent.id()),
                                        icon!("add"),
                                        "Añadir",
                                        !busy,
                                    )
                                    && let Some(from) = from
                                {
                                    let spec = manage::spec_of(from, project.as_deref());
                                    run = Some(Box::new(move |p| {
                                        manage::add(agent, &spec, Scope::Project, p)
                                            .err()
                                            .into_iter()
                                            .collect()
                                    }));
                                }
                                if state == Sync::Differs
                                    && chip_icon(
                                        ui,
                                        ("sync", agent.id()),
                                        icon!("sync"),
                                        "Usar el de Claude",
                                        !busy,
                                    )
                                    && let (Some(from), Some(entry)) = (from, entry)
                                {
                                    let spec = manage::spec_of(from, project.as_deref());
                                    let entry = entry.clone();
                                    run = Some(Box::new(move |p| {
                                        manage::update(&entry, &spec, p).err().into_iter().collect()
                                    }));
                                }
                                if let Some(entry) = entry {
                                    let tip = if entry.disabled {
                                        "Activar"
                                    } else {
                                        "Desactivar"
                                    };
                                    if chip_icon(
                                        ui,
                                        ("power-f", agent.id()),
                                        icon!("power"),
                                        tip,
                                        !busy,
                                    ) {
                                        let entry = entry.clone();
                                        run = Some(Box::new(move |p| {
                                            let done = if entry.disabled {
                                                manage::enable(&entry, p)
                                            } else {
                                                manage::disable(&entry, p)
                                            };
                                            done.err().into_iter().collect()
                                        }));
                                    }
                                }
                            })
                            .on_hover_text(about);
                        }
                    });
                    if spec
                        .headers
                        .keys()
                        .chain(spec.env.keys())
                        .any(|k| is_secret(k))
                    {
                        let text = if reveal {
                            "Ocultar valores"
                        } else {
                            "Mostrar valores"
                        };
                        if dialog::button(ui, text, Kind::Ghost, true).clicked() {
                            reveal = !reveal;
                        }
                    }
                    if source.is_none() {
                        let missing: Vec<Agent> = self
                            .installed
                            .iter()
                            .copied()
                            .filter(|&a| !group.iter().any(|s| s.agent == a))
                            .collect();
                        ui.horizontal_wrapped(|ui| {
                            for agent in missing {
                                let text = format!("Copiar a {}", agent.name());
                                if dialog::button(ui, &text, Kind::Ghost, !busy).clicked() {
                                    let mut spec = spec.clone();
                                    spec.name = server.name.clone();
                                    let scope = if server.scope == Scope::Global {
                                        Scope::Global
                                    } else {
                                        Scope::Project
                                    };
                                    run = Some(Box::new(move |p| {
                                        manage::add(agent, &spec, scope, p)
                                            .err()
                                            .into_iter()
                                            .collect()
                                    }));
                                }
                            }
                        });
                    }
                });
        });
        if test {
            self.start_probe(ctx, &group);
        }
        if let Some(work) = run {
            self.start(ctx, key.clone(), false, work);
        }
        next.or_else(|| (!closed).then_some(Open::Details { key, reveal }))
    }
}

/// La ficha de un agente en «Aplicado en»: su estado por color y sus acciones.
fn agent_chip(
    ui: &mut Ui,
    name: &str,
    mark: egui::Color32,
    add: impl FnOnce(&mut Ui),
) -> egui::Response {
    egui::Frame::NONE
        .fill(if mark == WARNING.get() {
            WARNING.get().gamma_multiply(0.15)
        } else {
            theme::overlay(13)
        })
        .corner_radius(11)
        .inner_margin(Margin {
            left: 8,
            right: 4,
            top: 2,
            bottom: 2,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.5, mark);
                ui.label(RichText::new(name).size(12.0).color(TEXT.get()));
                add(ui);
            });
        })
        .response
}

fn chip_icon(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    source: egui::ImageSource<'_>,
    tip: &str,
    enabled: bool,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    icon_button(ui, rect.center(), id, source, tip, enabled).clicked()
}
