//! Sección Tutti: lo que hay en la carpeta `.tutti` del proyecto (docs, roadmap, specs, hooks, steering, skills)
//! en un acordeón: solo una sección abierta a la vez; la abierta ocupa el alto que sobra y las demás quedan en su cabecera.

mod choice;
mod form;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, FontId, Image, Key, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, TextEdit, Ui,
    UiBuilder, pos2, vec2,
};

use crate::functions::tutti::forms::{self, Form};
use crate::functions::tutti::{Data, Row, Section, create_item, plain, read_data, tutti_dir};
use crate::ui::glyphs::chevron;
use crate::ui::icons;
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT, overlay};

const HEAD: f32 = 28.0;
const ROW: f32 = 28.0;
const ICON: f32 = 14.0;
const REFRESH: Duration = Duration::from_secs(2);

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Docs => "Documentación",
            Section::Roadmap => "Roadmap",
            Section::Specs => "Specs",
            Section::Hooks => "Hooks",
            Section::Steering => "Steering",
            Section::Skills => "Skills",
            Section::Agents => "Instrucciones para agentes",
        }
    }

    /// Texto del botón «+» (y del botón vacío); las instrucciones para agentes no añaden nada.
    fn add_tip(self) -> Option<&'static str> {
        match self {
            Section::Docs => Some("Nuevo documento"),
            Section::Roadmap => Some("Crear roadmap"),
            Section::Specs => Some("Nuevo cambio"),
            Section::Hooks => Some("Nuevo hook"),
            Section::Steering => Some("Nuevo steering"),
            Section::Skills => Some("Nueva skill"),
            Section::Agents => None,
        }
    }
}

struct Creating {
    section: Section,
    name: String,
    error: Option<String>,
}

pub struct TuttiView {
    project: Option<PathBuf>,
    open: Option<Section>,
    data: Data,
    loaded: Option<Instant>,
    expanded: HashSet<PathBuf>,
    creating: Option<Creating>,
    /// Formulario abierto para crear un hook, un steering o una skill.
    form: Option<Form>,
    /// Sección cuyo diálogo «¿Cómo quieres crearlo?» está abierto.
    choice: Option<Section>,
}

impl Default for TuttiView {
    fn default() -> Self {
        Self {
            project: None,
            open: Self::saved_open(),
            data: Data::default(),
            loaded: None,
            expanded: HashSet::new(),
            creating: None,
            form: None,
            choice: None,
        }
    }
}

/// Clave con la que la app anterior recordaba la sección abierta.
const OPEN_KEY: &str = "tutti.tutti.open";

impl TuttiView {
    /// La sección abierta la última vez: Documentación si no hay nada guardado; vacío = todas cerradas.
    fn saved_open() -> Option<Section> {
        match crate::functions::storage::get(OPEN_KEY) {
            None => Some(Section::Docs),
            Some(id) => Section::ALL.into_iter().find(|s| s.id() == id),
        }
    }

    fn set_open(&mut self, open: Option<Section>) {
        self.open = open;
        crate::functions::storage::set(OPEN_KEY, open.map_or("", Section::id));
    }

    /// Cambia de proyecto (o lo cierra) y vuelve a leer.
    pub fn set_project(&mut self, project: Option<&Path>) {
        if self.project.as_deref() != project {
            self.project = project.map(Path::to_path_buf);
            self.expanded.clear();
            self.creating = None;
            self.form = None;
            self.choice = None;
            self.loaded = None;
        }
    }

    fn root(&self) -> Option<PathBuf> {
        self.project.as_deref().map(tutti_dir)
    }

    fn refresh(&mut self) {
        if let (Some(project), Some(root)) = (self.project.clone(), self.root()) {
            self.data = read_data(&project, &root);
            self.loaded = Some(Instant::now());
        }
    }

    fn count(&self, s: Section) -> Option<usize> {
        let n = match s {
            Section::Docs => self
                .data
                .docs
                .iter()
                .map(|r| if r.is_dir { r.children.len() } else { 1 })
                .sum(),
            Section::Specs => self.data.specs.len(),
            Section::Hooks => self.data.hooks.len(),
            Section::Steering => self.data.steering.len(),
            Section::Skills => self.data.skills.len(),
            Section::Roadmap | Section::Agents => return None,
        };
        (s != Section::Docs || n > 0).then_some(n)
    }

    /// Dibuja la sección; devuelve el archivo que se debe abrir en el editor.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let root = self.root()?;
        let ctx = ui.ctx().clone();
        if self.loaded.is_none_or(|t| t.elapsed() > REFRESH) {
            self.refresh();
        }
        ctx.request_repaint_after(REFRESH);

        if !root.exists() {
            let area = ui.available_rect_before_wrap();
            let button = Rect::from_center_size(
                area.center(),
                vec2(220.0_f32.min(area.width() - 24.0), 30.0),
            );
            let name = root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if dashed_button(ui, button, &format!("Crear {name}"), true) {
                let _ = std::fs::create_dir_all(&root);
                self.refresh();
            }
            return None;
        }

        let mut opened = None;
        let area = ui.available_rect_before_wrap().shrink2(vec2(8.0, 0.0));
        let n = Section::ALL.len() as f32;
        let mut y = area.top();
        for s in Section::ALL {
            let is_open = self.open == Some(s);
            let height = if is_open {
                (area.height() - (n - 1.0) * HEAD).max(HEAD)
            } else {
                HEAD
            };
            let rect = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), height));
            y += height;
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                self.section(ui, &root, s, rect, &mut opened);
            });
        }
        if let Some(s) = self.choice {
            match choice::show(&ctx, s) {
                Some(choice::Pick::Form) => {
                    self.choice = None;
                    self.form = Some(Form::new(s));
                }
                Some(choice::Pick::Close) => self.choice = None,
                None => {}
            }
        }
        opened
    }

    fn section(
        &mut self,
        ui: &mut Ui,
        root: &Path,
        s: Section,
        rect: Rect,
        opened: &mut Option<PathBuf>,
    ) {
        let is_open = self.open == Some(s);
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), HEAD));
        let tip = s
            .add_tip()
            .filter(|_| s != Section::Roadmap || self.data.roadmap.is_none());
        let (toggle, add) = header(ui, head, s, is_open, self.count(s), tip);
        if add {
            self.set_open(Some(s));
            self.refresh();
            if s == Section::Roadmap {
                self.create_roadmap(root, opened);
            } else if forms::has_form(s) {
                self.creating = None;
                self.choice = Some(s);
            } else {
                self.form = None;
                self.creating = Some(Creating {
                    section: s,
                    name: String::new(),
                    error: None,
                });
            }
        } else if toggle {
            self.set_open(if is_open { None } else { Some(s) });
        }
        if !is_open {
            return;
        }
        let body = Rect::from_min_max(pos2(rect.left(), head.bottom()), rect.max);
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ScrollArea::vertical()
                .id_salt(("tutti-section", s as u8))
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if self.creating.as_ref().is_some_and(|c| c.section == s) {
                        self.create_row(ui, root, opened);
                    }

                    self.body(ui, s, opened);
                    ui.add_space(8.0);
                });
        });
    }

    fn body(&mut self, ui: &mut Ui, s: Section, opened: &mut Option<PathBuf>) {
        let creating_here = self.creating.as_ref().is_some_and(|c| c.section == s)
            || self.form.as_ref().is_some_and(|f| f.section == s);
        match s {
            Section::Agents => self.agents_body(ui, opened),
            Section::Roadmap => {
                if let Some(path) = self.data.roadmap.clone() {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if self
                        .row(ui, &plain(name, path, false), 20.0, false)
                        .clicked()
                    {
                        *opened = self.data.roadmap.clone();
                    }
                } else if !creating_here {
                    Self::empty_note(ui);
                }
            }
            _ => {
                let rows = match s {
                    Section::Docs => self.data.docs.clone(),
                    Section::Specs => self.data.specs.clone(),
                    Section::Hooks => self.data.hooks.clone(),
                    Section::Steering => self.data.steering.clone(),
                    _ => self.data.skills.clone(),
                };
                for r in &rows {
                    self.tree_row(ui, r, 0, opened);
                }
                if rows.is_empty() && !creating_here {
                    Self::empty_note(ui);
                }
            }
        }
    }

    fn tree_row(&mut self, ui: &mut Ui, r: &Row, depth: usize, opened: &mut Option<PathBuf>) {
        let group = !r.children.is_empty();
        let open = self.expanded.contains(&r.path);
        let left = 12.0 + depth as f32 * 16.0;
        let resp = self.row(ui, r, left + if group { 0.0 } else { 8.0 }, group);
        if group {
            // la flecha va dentro de `row`; aquí solo se plega
            if resp.clicked() && !self.expanded.remove(&r.path) {
                self.expanded.insert(r.path.clone());
            }
            if open {
                for c in &r.children {
                    self.tree_row(ui, c, depth + 1, opened);
                }
            }
        } else if resp.clicked() {
            *opened = Some(r.target.clone());
        }
    }

    /// Una fila de la sección: icono, nombre y etiqueta a la derecha. Con `group` lleva flecha.
    fn row(&self, ui: &mut Ui, r: &Row, left: f32, group: bool) -> egui::Response {
        let (slot, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(slot, 4.0, ACCENT_BG);
        }
        let cy = slot.center().y;
        let mut x = slot.left() + left;
        if group {
            chevron(
                ui.painter(),
                pos2(x + 7.0, cy),
                self.expanded.contains(&r.path),
                MUTED,
            );
            x += 16.0;
        }
        let open = group && self.expanded.contains(&r.path);
        if !group || !r.name.is_empty() {
            if let Some(src) = icons::source(&r.name, r.is_dir, open, false) {
                Image::new(src)
                    .fit_to_exact_size(vec2(ICON, ICON))
                    .paint_at(
                        ui,
                        Rect::from_min_size(pos2(x, cy - ICON / 2.0), vec2(ICON, ICON)),
                    );
            }
        }
        x += ICON + 6.0;
        let mut right = slot.right() - 8.0;
        if let Some(badge) = &r.badge {
            let g = ui
                .painter()
                .layout_no_wrap(badge.clone(), FontId::proportional(9.0), MUTED);
            let pill = Rect::from_center_size(
                pos2(right - (g.size().x + 12.0) / 2.0, cy),
                vec2(g.size().x + 12.0, 15.0),
            );
            ui.painter().rect_filled(pill, 4.0, overlay(18));
            ui.painter()
                .galley(pill.center() - g.size() / 2.0, g, MUTED);
            right = pill.left() - 6.0;
        }
        let color = if r.error {
            crate::ui::theme::DANGER
        } else {
            TEXT
        };
        let galley = ui.painter().layout(
            r.name.clone(),
            FontId::proportional(12.0),
            color,
            (right - x).max(10.0),
        );
        // El texto se recorta al hueco que queda, para no pisar la etiqueta.
        let clip = Rect::from_min_max(pos2(x, slot.top()), pos2(right, slot.bottom()));
        ui.painter_at(clip)
            .galley(pos2(x, cy - galley.size().y / 2.0), galley, color);
        resp.on_hover_text(r.path.display().to_string())
    }

    /// Lo que se ve en una sección sin nada todavía.
    fn empty_note(ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(egui::RichText::new("Vacío").size(11.0).color(MUTED));
        });
    }

    fn agents_body(&mut self, ui: &mut Ui, opened: &mut Option<PathBuf>) {
        let (status, file) = match &self.data.agents_md {
            None => ("AGENTS.md no existe", None),
            Some((f, false)) => ("AGENTS.md no apunta a .tutti", Some(f.clone())),
            Some((f, true)) => ("AGENTS.md apunta a .tutti", Some(f.clone())),
        };
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "El archivo AGENTS.md: lo primero que leen los agentes de tu proyecto. Aquí apunta a .tutti para que sepan dónde está el resto.",
                )
                .size(11.0)
                .color(MUTED),
            );
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let ok = file.is_some() && status.contains("apunta a");
            ui.label(egui::RichText::new(status).size(11.0).color(
                if ok && !status.contains("no apunta") {
                    ACCENT
                } else {
                    TEXT
                },
            ));
        });
        if let Some(file) = file {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                if ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new("Abrir AGENTS.md")
                                .size(11.0)
                                .color(MUTED)
                                .underline(),
                        )
                        .sense(Sense::click()),
                    )
                    .clicked()
                {
                    *opened = Some(file);
                }
            });
        }
    }

    fn create_roadmap(&mut self, root: &Path, opened: &mut Option<PathBuf>) {
        let file = root.join("roadmap.md");
        if !file.exists() {
            let _ = std::fs::create_dir_all(root);
            let template = "# Roadmap\n\nUna fase por «##»; cada ítem es una spec. Empiézalo con su `nombre-del-cambio` (la carpeta en .tutti/specs) para vincularlo.\n\n## Fase 1 — Base\n\n- [ ] `primer-cambio` — qué entrega\n- [ ] `segundo-cambio` — qué entrega\n\n## Fase 2 — \n\n- [ ] \n";
            let _ = std::fs::write(&file, template);
        }
        self.refresh();
        *opened = Some(file);
    }

    /// Título de la pestaña del formulario abierto, si lo hay.
    pub fn form_title(&self) -> Option<&'static str> {
        self.form.as_ref().map(|f| match f.section {
            Section::Hooks => "Nuevo hook",
            Section::Steering => "Nuevo steering",
            _ => "Nueva skill",
        })
    }

    /// Cierra el formulario sin crear nada.
    pub fn cancel_form(&mut self) {
        self.form = None;
    }

    /// El formulario de creación (hook, steering o skill), a pantalla completa; devuelve el archivo creado.
    pub fn form_ui(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let root = self.root()?;
        let dir = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let f = self.form.as_mut()?;
        match form::show(ui, f, &dir) {
            form::Outcome::Editing => None,
            form::Outcome::Cancel => {
                self.form = None;
                None
            }
            form::Outcome::Submit => {
                f.tried = true;
                match f.create(&root) {
                    Ok(file) => {
                        self.form = None;
                        self.refresh();
                        Some(file)
                    }
                    Err(e) => {
                        f.error = Some(e);
                        None
                    }
                }
            }
        }
    }

    /// Fila con el campo de texto para el nombre de lo nuevo.
    fn create_row(&mut self, ui: &mut Ui, root: &Path, opened: &mut Option<PathBuf>) {
        let Some(c) = self.creating.as_mut() else {
            return;
        };
        let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let input = Rect::from_min_max(
            pos2(slot.left() + 12.0, slot.top() + 2.0),
            pos2(slot.right() - 4.0, slot.bottom() - 2.0),
        );
        let response = ui.put(
            input,
            TextEdit::singleline(&mut c.name)
                .id(ui.scope_id().with("tutti-create"))
                .hint_text(if c.section == Section::Skills {
                    "Nombre de la skill"
                } else {
                    "Nombre del archivo"
                })
                .font(FontId::proportional(12.0))
                .text_color(TEXT)
                .frame(egui::Frame::NONE.fill(overlay(20)).corner_radius(3.0))
                .margin(egui::Margin::symmetric(6, 1)),
        );
        if !response.has_focus() && !response.lost_focus() {
            response.request_focus();
        }
        if let Some(error) = &c.error {
            ui.painter().text(
                pos2(input.left(), slot.bottom() + 2.0),
                Align2::LEFT_TOP,
                error,
                FontId::proportional(11.0),
                crate::ui::theme::DANGER,
            );
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if escape || (response.lost_focus() && !enter) {
            self.creating = None;
            return;
        }
        if !enter {
            return;
        }
        let name = c.name.trim().to_owned();
        if name.is_empty() {
            self.creating = None;
            return;
        }
        match create_item(root, c.section, &name) {
            Ok(file) => {
                self.creating = None;
                self.refresh();
                *opened = Some(file);
            }
            Err(e) => {
                c.error = Some(e);
                response.request_focus();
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
            ui.painter().rect_filled(r, 6.0, ACCENT_BG);
            ACCENT
        } else {
            MUTED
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
    let color = if resp.hovered() { ACCENT } else { TEXT };
    chevron(
        ui.painter(),
        pos2(rect.left() + 10.0, rect.center().y),
        open,
        if resp.hovered() { ACCENT } else { MUTED },
    );
    let galley =
        ui.painter()
            .layout_no_wrap(s.title().to_owned(), FontId::proportional(12.0), color);
    let tx = rect.left() + 22.0;
    let ty = rect.center().y - galley.size().y / 2.0;
    let width = galley.size().x;
    ui.painter().galley(pos2(tx, ty), galley.clone(), color);
    // Falso negrita, como el título del explorador.
    ui.painter().galley(pos2(tx + 0.5, ty), galley, color);
    if let Some(n) = count {
        let g = ui
            .painter()
            .layout_no_wrap(n.to_string(), FontId::proportional(10.0), ACCENT);
        let pill = Rect::from_min_size(
            pos2(tx + width + 6.0, rect.center().y - 8.0),
            vec2(g.size().x + 14.0, 16.0),
        );
        ui.painter()
            .rect_filled(pill, 8.0, ACCENT.gamma_multiply(0.25));
        ui.painter()
            .galley(pill.center() - g.size() / 2.0, g, ACCENT);
    }
    (resp.clicked(), add_clicked)
}

/// Botón de borde discontinuo (lo que hay donde todavía no hay nada). Devuelve si se pulsó.
fn dashed_button(ui: &mut Ui, rect: Rect, text: &str, enabled: bool) -> bool {
    let resp = ui.interact(
        rect,
        ui.scope_id().with(("tutti-dashed", text)),
        Sense::click(),
    );
    let hovered = resp.hovered() && enabled;
    let (border, fg) = if hovered {
        (ACCENT, ACCENT)
    } else {
        (crate::ui::theme::LINE, MUTED)
    };
    if hovered {
        ui.painter().rect_filled(rect, 6.0, ACCENT_BG);
    }
    let pts: Vec<Pos2> = vec![
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    ui.painter()
        .extend(Shape::dashed_line(&pts, Stroke::new(1.0, border), 4.0, 3.0));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        fg,
    );
    resp.clicked()
}
