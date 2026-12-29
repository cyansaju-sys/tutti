//! Sección Tutti: lo que hay en la carpeta `.tutti` del proyecto (docs, roadmap, specs, hooks, steering,
//! skills), los servidores MCP y el AGENTS.md, en un acordeón: solo una sección abierta a la vez; la
//! abierta ocupa el alto que sobra y las demás quedan en su cabecera.

mod agents;
mod choice;
mod form;
mod mcp;
mod parts;
mod picker;
mod roadmap;
mod sections;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, FontId, Image, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};

use self::choice::SpecPick;
use self::picker::Picker;
use crate::functions::ai::agents::{self as installed, Agent};
use crate::functions::tutti::agents_md::{self, Pointer, Source};
use crate::functions::tutti::ask;
use crate::functions::tutti::forms::{self, Form};
use crate::functions::tutti::roadmap::Roadmap;
use crate::functions::tutti::{Data, Section, create_spec, ensure_dir, read_data, tutti_dir};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::glyphs::chevron;
use crate::ui::icons;
use crate::ui::splitter;
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT};

const HEAD: f32 = 28.0;
const ICON: f32 = 14.0;
const REFRESH: Duration = Duration::from_secs(2);
/// Cada cuánto se vuelve a mirar qué agentes hay instalados.
const DETECT: Duration = Duration::from_secs(15);

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Docs => t("tutti.docs"),
            Section::Roadmap => t("tutti.roadmap"),
            Section::Specs => t("tutti.specs"),
            Section::Hooks => t("tutti.hooks"),
            Section::Steering => t("tutti.steering"),
            Section::Skills => t("tutti.skills"),
            Section::Mcp => t("tutti.mcp"),
            Section::Agents => t("tutti.agentsTitle"),
        }
    }

    /// Texto del botón «+»; las instrucciones para agentes no añaden nada.
    pub fn add_tip(self) -> Option<&'static str> {
        match self {
            Section::Docs => Some(t("tutti.docsTip")),
            Section::Roadmap => Some(t("tutti.add.roadmap")),
            Section::Specs => Some(t("tutti.add.specs")),
            Section::Hooks => Some(t("tutti.add.hooks")),
            Section::Steering => Some(t("tutti.add.steering")),
            Section::Skills => Some(t("tutti.add.skills")),
            Section::Mcp => Some(t("mcp.addTip")),
            Section::Agents => None,
        }
    }
}

/// El documento que se está creando.
struct Creating {
    /// Posición en `DOC_CATEGORIES`.
    category: usize,
    name: String,
    error: Option<String>,
}

/// Algo que hay que pedirle a un agente: `app.rs` lo abre con ello como tarea.
pub struct Ask {
    pub agent: Agent,
    pub prompt: String,
}

enum Dialog {
    /// Nueva spec: lo que se quiere.
    Spec {
        text: String,
        error: Option<String>,
        fresh: bool,
    },
    /// Permitir los hooks del proyecto.
    Trust,
    /// Generar el contexto pisaría lo escrito.
    ReplaceContext,
}

impl Dialog {
    fn spec(text: String) -> Self {
        Dialog::Spec {
            text,
            error: None,
            fresh: true,
        }
    }
}

#[derive(Default)]
pub struct TuttiView {
    project: Option<PathBuf>,
    /// Sección abierta; `None` hasta leer la guardada.
    open: Option<Option<Section>>,
    data: Data,
    roadmap: Option<Roadmap>,
    pointer: Option<Pointer>,
    sources: Vec<Source>,
    show_sources: bool,
    loaded: Option<Instant>,
    /// Categorías y specs desplegadas.
    expanded: HashSet<String>,
    /// Fases del roadmap que se abrieron o cerraron (por defecto solo la actual está abierta).
    toggled: HashSet<usize>,
    creating: Option<Creating>,
    /// Formulario abierto para un hook, un steering o una skill.
    form: Option<Form>,
    /// El diálogo «¿Cómo quieres crear el hook?», si está abierto.
    choice: Option<choice::Choice>,
    /// A quién se le piden las cosas y cuándo se buscaron los instalados.
    picker: Picker,
    detected: Option<Instant>,
    ask: Option<Ask>,
    dialog: Option<Dialog>,
    mcp: mcp::McpPanel,
    notices: Vec<(bool, String)>,
    /// Se ha reescrito algún archivo que puede estar abierto en el editor.
    changed: bool,
}

/// Clave con la que la app anterior recordaba la sección abierta.
const OPEN_KEY: &str = "tutti.tutti.open";

/// El icono de un archivo o carpeta, centrado en `center`.
fn file_icon(ui: &Ui, name: &str, dir: bool, open: bool, center: Pos2) {
    if let Some(src) = icons::source(name, dir, open, false) {
        let size = vec2(ICON, ICON);
        Image::new(src)
            .fit_to_exact_size(size)
            .paint_at(ui, Rect::from_center_size(center, size));
    }
}

impl TuttiView {
    /// La abierta la última vez: Documentación si no hay nada guardado; vacío = todas cerradas.
    fn open_section(&mut self) -> Option<Section> {
        *self
            .open
            .get_or_insert_with(|| match crate::functions::system::storage::get(OPEN_KEY) {
                None => Some(Section::Docs),
                Some(id) => Section::ALL.into_iter().find(|s| s.id() == id),
            })
    }

    fn set_open(&mut self, open: Option<Section>) {
        self.open = Some(open);
        crate::functions::system::storage::set(OPEN_KEY, open.map_or("", Section::id));
        self.loaded = None;
    }

    /// Cambia de proyecto (o lo cierra) y vuelve a leer.
    pub fn set_project(&mut self, project: Option<&Path>) {
        if self.project.as_deref() != project {
            let mut mcp = std::mem::take(&mut self.mcp);
            mcp.set_project(project);
            let picker = std::mem::take(&mut self.picker);
            *self = Self {
                picker,
                project: project.map(Path::to_path_buf),
                open: self.open,
                mcp,
                ..Self::default()
            };
        }
    }

    /// Avisos (error, texto) pendientes de enseñar.
    pub fn take_notices(&mut self) -> Vec<(bool, String)> {
        let mut out = std::mem::take(&mut self.notices);
        out.append(&mut self.mcp.notices);
        out
    }

    /// Si se ha reescrito algún archivo desde la última vez.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Lo que se ha pedido a un agente desde la última vez.
    pub fn take_ask(&mut self) -> Option<Ask> {
        self.ask.take()
    }

    fn detect(&mut self) {
        if self.detected.is_none_or(|at| at.elapsed() > DETECT) {
            self.picker.set_list(installed::detect());
            self.detected = Some(Instant::now());
        }
    }

    fn can_ask(&self) -> bool {
        self.picker.current().is_some()
    }

    /// El texto que explica un botón que pide algo al agente: sin ninguno, por qué está apagado.
    fn ask_tip(&self, tip: &'static str) -> &'static str {
        if self.can_ask() { tip } else { t("sa.noAgent") }
    }

    /// Deja la petición para que `app.rs` abra el agente con ella.
    fn send(&mut self, prompt: String) {
        if let Some(agent) = self.picker.current().cloned() {
            self.notices
                .push((false, tv("sa.sent", &[("agent", &agent.name)])));
            self.ask = Some(Ask { agent, prompt });
        }
    }

    fn error(&mut self, text: String) {
        self.notices.push((true, text));
    }

    fn refresh(&mut self) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.data = read_data(&project);
        self.roadmap = Some(crate::functions::tutti::roadmap::state(&project));
        self.pointer = Some(agents_md::state(&project));
        // Contar el contexto puede preguntar a git: solo cuando se ve.
        if self.open == Some(Some(Section::Agents)) {
            self.sources = agents_md::sources(&project);
        }
        self.loaded = Some(Instant::now());
    }

    fn count(&self, s: Section) -> Option<usize> {
        match s {
            Section::Docs => Some(self.data.doc_count()).filter(|&n| n > 0),
            Section::Specs => Some(self.data.specs.len()),
            Section::Hooks => Some(self.data.hooks.len()),
            Section::Steering => Some(self.data.steering.len()),
            Section::Skills => Some(self.data.skills.len()),
            Section::Roadmap | Section::Mcp | Section::Agents => None,
        }
    }

    /// Dibuja la sección; devuelve el archivo que se debe abrir en el editor.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let Some(project) = self.project.clone() else {
            ui.add_space(8.0);
            parts::note(ui, t("tutti.noProject"), MUTED.get());
            return None;
        };
        let ctx = ui.ctx().clone();
        let open = self.open_section();
        if self.loaded.is_none_or(|t| t.elapsed() > REFRESH) {
            self.refresh();
        }
        ctx.request_repaint_after(REFRESH);
        self.detect();

        // Sin `.tutti` ni `.agents` no hay nada que enseñar: se ofrece crearlo, en medio.
        if !tutti_dir(&project).exists() {
            let area = ui.available_rect_before_wrap();
            let button = Rect::from_center_size(
                area.center(),
                vec2(220.0_f32.min(area.width() - 24.0), 28.0),
            );
            if parts::filled_button(ui, button, t("tutti.createDir")) {
                if let Err(e) = ensure_dir(&project, "") {
                    self.error(e);
                }
                self.refresh();
            }
            return None;
        }

        let mut opened = None;
        let area = ui.available_rect_before_wrap().shrink2(vec2(8.0, 0.0));
        let n = Section::ALL.len() as f32;
        let mut y = area.top();
        for s in Section::ALL {
            let height = if open == Some(s) {
                (area.height() - (n - 1.0) * HEAD - 8.0).max(HEAD)
            } else {
                HEAD
            };
            let rect = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), height));
            let first = y == area.top();
            y += height;
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                self.section(ui, s, rect, &mut opened);
            });
            // La misma raya que entre las secciones de los otros paneles, de lado a lado.
            if !first {
                let line = Rect::from_x_y_ranges(area.x_range(), rect.top()..=rect.top());
                splitter::line(ui, line.expand2(vec2(8.0, 0.0)));
            }
        }
        self.popups(&ctx, &project, &mut opened);
        opened
    }

    fn dialogs(&mut self, ctx: &egui::Context, opened: &mut Option<PathBuf>) {
        let (Some(project), Some(open)) = (self.project.clone(), self.dialog.take()) else {
            return;
        };
        self.dialog = match open {
            Dialog::ReplaceContext => {
                let (mut accept, mut cancel) = (false, false);
                let closed = dialog::show(ctx, "tutti-context", 400.0, None, |ui| {
                    dialog::text(ui, t("ctx.replace"));
                    dialog::actions(ui, |ui| {
                        accept = dialog::button(ui, t("dlg.accept"), Kind::Primary, true).clicked();
                        cancel = dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked();
                    });
                });
                if accept {
                    self.generate_context();
                }
                (!accept && !cancel && !closed).then_some(Dialog::ReplaceContext)
            }
            Dialog::Trust => {
                let (mut accept, mut cancel) = (false, false);
                let closed = dialog::show(
                    ctx,
                    "tutti-trust",
                    400.0,
                    Some(t("tutti.hookTrustTitle")),
                    |ui| {
                        dialog::text(ui, t("tutti.hookWarn"));
                        dialog::actions(ui, |ui| {
                            accept = dialog::button(ui, t("tutti.hookTrust"), Kind::Primary, true)
                                .clicked();
                            cancel =
                                dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked();
                        });
                    },
                );
                if accept {
                    crate::functions::tutti::hooks::set_trusted(&project, true);
                    self.refresh();
                }
                (!accept && !cancel && !closed).then_some(Dialog::Trust)
            }
            Dialog::Spec {
                mut text,
                mut error,
                fresh,
            } => match choice::spec(ctx, &mut text, error.as_deref(), fresh, &mut self.picker) {
                Some(SpecPick::Send) => {
                    self.send(ask::plan(&project, &text));
                    None
                }
                Some(SpecPick::Close) => None,
                pick => {
                    if pick == Some(SpecPick::Empty) {
                        match create_spec(&project, &text) {
                            Ok(file) => {
                                *opened = Some(file);
                                self.refresh();
                                return;
                            }
                            Err(e) => error = Some(e),
                        }
                    }
                    Some(Dialog::Spec {
                        text,
                        error,
                        fresh: false,
                    })
                }
            },
        };
    }

    fn section(&mut self, ui: &mut Ui, s: Section, rect: Rect, opened: &mut Option<PathBuf>) {
        let is_open = self.open == Some(Some(s));
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), HEAD));
        let tip = s
            .add_tip()
            .filter(|_| s != Section::Roadmap || self.roadmap.as_ref().is_some_and(|r| !r.exists));
        let (toggle, add) = header(ui, head, s, is_open, self.count(s), tip);
        if add {
            self.set_open(Some(s));
            self.create(s, opened);
        } else if toggle {
            self.set_open(if is_open { None } else { Some(s) });
        }
        if !is_open {
            return;
        }
        let body = Rect::from_min_max(pos2(rect.left(), head.bottom()), rect.max);
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            ScrollArea::vertical()
                .id_salt(("tutti-section", s as u8))
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.body(ui, s, opened);
                });
        });
    }

    /// Lo que hace el «+» de una sección.
    fn create(&mut self, s: Section, opened: &mut Option<PathBuf>) {
        self.refresh();
        match s {
            Section::Docs => self.start_doc(),
            Section::Roadmap => self.create_roadmap(opened),
            Section::Specs => self.dialog = Some(Dialog::spec(String::new())),
            Section::Mcp => self.mcp.add(),
            Section::Hooks => self.choice = Some(choice::Choice::default()),
            _ if forms::has_form(s) => self.form = Some(Form::new(s)),
            _ => {}
        }
    }

    /// El «+» de la sección que se ve sola (en «Personalización»).
    pub fn add(&mut self, s: Section, opened: &mut Option<PathBuf>) {
        self.create(s, opened);
    }

    /// Una sola sección, sin acordeón; devuelve el archivo que se debe abrir en el editor.
    pub fn only(&mut self, ui: &mut Ui, s: Section) -> Option<PathBuf> {
        let project = self.project.clone()?;
        let ctx = ui.ctx().clone();
        // Sin tocar la que recuerda el apartado Tutti.
        let before = self.open.replace(Some(s));
        if self.loaded.is_none_or(|t| t.elapsed() > REFRESH) || before != Some(Some(s)) {
            self.refresh();
        }
        ctx.request_repaint_after(REFRESH);
        self.detect();
        let mut opened = None;
        if !tutti_dir(&project).exists() {
            if dialog::button(ui, t("tutti.createDir"), Kind::Primary, true).clicked() {
                if let Err(e) = ensure_dir(&project, "") {
                    self.error(e);
                }
                self.refresh();
            }
        } else {
            ScrollArea::vertical()
                .id_salt(("tutti-only", s as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.body(ui, s, &mut opened);
                });
        }
        self.popups(&ctx, &project, &mut opened);
        self.open = before;
        opened
    }

    /// Los diálogos que abren las secciones.
    fn popups(&mut self, ctx: &egui::Context, project: &Path, opened: &mut Option<PathBuf>) {
        if let Some(mut open) = self.choice.take() {
            match choice::show(ctx, &mut open, &mut self.picker) {
                Some(choice::Pick::Form) => self.form = Some(Form::new(Section::Hooks)),
                Some(choice::Pick::Send(idea)) => self.send(ask::hook(project, &idea)),
                Some(choice::Pick::Close) => {}
                None => self.choice = Some(open),
            }
        }
        self.dialogs(ctx, opened);
        self.mcp.dialogs(ctx);
    }

    fn body(&mut self, ui: &mut Ui, s: Section, opened: &mut Option<PathBuf>) {
        match s {
            Section::Docs => self.docs_body(ui, opened),
            Section::Roadmap => self.roadmap_body(ui, opened),
            Section::Specs => self.specs_body(ui, opened),
            Section::Hooks => self.hooks_body(ui, opened),
            Section::Steering => self.steering_body(ui, opened),
            Section::Skills => self.skills_body(ui, opened),
            Section::Mcp => self.mcp.body(ui),
            Section::Agents => self.agents_body(ui, opened),
        }
        ui.add_space(8.0);
    }

    /// Título de la pestaña del formulario abierto, si lo hay.
    pub fn form_title(&self) -> Option<&'static str> {
        self.form.as_ref().map(Form::title)
    }

    /// Cierra el formulario sin crear nada.
    pub fn cancel_form(&mut self) {
        self.form = None;
    }

    /// El formulario (hook, steering o skill) en la zona del editor; devuelve el archivo creado.
    pub fn form_ui(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let project = self.project.clone()?;
        let dir = crate::functions::tutti::dir_name(&project);
        self.detect();
        let has_agent = self.picker.current().is_some();
        let f = self.form.as_mut()?;
        // Lo que se le pedirá al agente si se crea bien.
        let mut request = None;
        let result = match form::show(ui, f, dir, &mut self.picker) {
            form::Outcome::Editing => return None,
            form::Outcome::Cancel => {
                self.form = None;
                return None;
            }
            form::Outcome::Submit => {
                f.tried = true;
                if f.problem().is_some() {
                    return None;
                }
                // El steering global no toca el proyecto; lo demás crea `.tutti` la primera vez.
                let global = f.section == Section::Steering && f.get("scope") == "global";
                let ready = if global || f.editing.is_some() {
                    Ok(tutti_dir(&project))
                } else {
                    ensure_dir(&project, "")
                };
                let made = ready.and_then(|root| f.create(&root));
                if let Ok(file) = &made
                    && has_agent
                    && f.section == Section::Skills
                    && f.get("useAgent") == "true"
                    && let Some(folder) = file.parent().and_then(Path::file_name)
                {
                    let folder = folder.to_string_lossy();
                    request = Some(ask::skill(&project, &folder, f.get("description")));
                }
                made
            }
            form::Outcome::Foundation => {
                let made = forms::create_foundation(&project);
                if made.is_ok() && has_agent && f.get("askFoundation") != "false" {
                    request = Some(ask::foundation(&project));
                }
                made
            }
        };
        match result {
            Ok(file) => {
                self.form = None;
                self.changed = true;
                self.refresh();
                // Con una petición, delante queda el agente y no el archivo.
                match request {
                    Some(prompt) => {
                        self.send(prompt);
                        // La ventana lo recoge en el siguiente fotograma.
                        ui.ctx().request_repaint();
                        None
                    }
                    None => Some(file),
                }
            }
            Err(e) => {
                if let Some(f) = &mut self.form {
                    f.error = Some(e);
                }
                None
            }
        }
    }
}

/// Cabecera de una sección: flecha y título en negrita, el contador y, a la derecha, el botón «+».
/// Devuelve (pulsada la cabecera, pulsado el «+»).
fn header(
    ui: &mut Ui,
    rect: Rect,
    s: Section,
    open: bool,
    count: Option<usize>,
    add: Option<&str>,
) -> (bool, bool) {
    let mut add_clicked = false;
    let mut right = rect.right() - 2.0;
    // El «+» solo se ve con el ratón sobre la cabecera o con la sección abierta.
    let show_add = open || ui.rect_contains_pointer(rect);
    if let (Some(tip), true) = (add, show_add) {
        let r = Rect::from_center_size(pos2(right - 12.0, rect.center().y), vec2(24.0, 24.0));
        right = r.left();
        let resp = ui.interact(
            r,
            ui.scope_id().with(("tutti-add", s as u8)),
            Sense::click(),
        );
        let color = if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, ACCENT_BG.get());
            ACCENT.get()
        } else {
            MUTED.get()
        };
        let c = r.center();
        let stroke = Stroke::new(1.3, color);
        ui.painter()
            .line_segment([c + vec2(-4.5, 0.0), c + vec2(4.5, 0.0)], stroke);
        ui.painter()
            .line_segment([c + vec2(0.0, -4.5), c + vec2(0.0, 4.5)], stroke);
        add_clicked = resp.on_hover_text(tip).clicked();
    }
    let title = Rect::from_min_max(rect.min, pos2(right, rect.max.y));
    let resp = ui.interact(
        title,
        ui.scope_id().with(("tutti-head", s as u8)),
        Sense::click(),
    );
    let color = if resp.hovered() {
        ACCENT.get()
    } else {
        TEXT.get()
    };
    chevron(
        ui.painter(),
        pos2(rect.left() + 10.0, rect.center().y),
        open,
        if resp.hovered() {
            ACCENT.get()
        } else {
            MUTED.get()
        },
    );
    let tx = rect.left() + 22.0;
    let number = count.map(|n| {
        ui.painter()
            .layout_no_wrap(n.to_string(), FontId::proportional(10.0), ACCENT.get())
    });
    let reserved = number.as_ref().map_or(0.0, |g| g.size().x + 20.0);
    let galley = parts::elided(ui, s.title(), 12.0, color, right - tx - reserved);
    let ty = rect.center().y - galley.size().y / 2.0;
    let width = galley.size().x;
    ui.painter().galley(pos2(tx, ty), galley.clone(), color);
    // Falso negrita, como el título del explorador.
    ui.painter().galley(pos2(tx + 0.5, ty), galley, color);
    if let Some(g) = number {
        let pill = Rect::from_min_size(
            pos2(tx + width + 6.0, rect.center().y - 8.0),
            vec2(g.size().x + 14.0, 16.0),
        );
        ui.painter()
            .rect_filled(pill, 8.0, ACCENT.get().gamma_multiply(0.25));
        ui.painter()
            .galley(pill.center() - g.size() / 2.0, g, ACCENT.get());
    }
    (resp.clicked(), add_clicked)
}
