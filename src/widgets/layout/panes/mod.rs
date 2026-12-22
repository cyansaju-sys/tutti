//! Los agentes abiertos: una fila de pestañas y una cuadrícula de hasta 6 terminales a la vista.

mod layout;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Key, Modifiers, Rect, ScrollArea, Sense,
    Stroke, Ui, UiBuilder, pos2, vec2,
};

use crate::functions::ai::agents::{self, Agent};
use crate::functions::orchestra::{self, launch};
use crate::functions::orchestra::{Hub, Mark, View};
use crate::i18n::{t, tv};
use crate::ui::icons;
use crate::ui::keys;
use crate::ui::tab;
use crate::ui::theme::{
    ACCENT, ACCENT_BG, DANGER, LINE, MUTED, OK, SURFACE, TERMINAL, TEXT, overlay,
};
use crate::widgets::editor::terminal::Terminal;
use crate::widgets::features::agents::icon;
use crate::widgets::layout::menu;
use layout::{Groups, MAX_VISIBLE, grid};

const HEADER: f32 = 24.0;
/// El de la tarjeta que los contiene (8), menos su borde.
const RADIUS: u8 = 7;
/// Entre paneles solo queda la línea que los separa.
const GAP: f32 = 1.0;

struct Pane {
    agent: Agent,
    terminal: Terminal,
    started: Instant,
}

#[derive(Default)]
pub struct Panes {
    groups: Groups,
    panes: HashMap<u32, Pane>,
    counter: u32,
    /// Se está mirando un archivo: la cuadrícula queda detrás de su fila de pestañas.
    files: bool,
    /// Procesos que acabaron mal o no arrancaron.
    errors: Vec<String>,
    /// Reparto de tareas: se entera de qué agentes hay abiertos.
    hub: Option<Hub>,
    /// Lo que el reparto quiere que se marque en las pestañas.
    view: Arc<View>,
}

/// Lo que se pide desde las pestañas o desde un hueco.
enum Pick {
    Group(usize),
    Focus(u32),
    Close(u32),
    Open(Agent),
    Files,
    Lead(u32),
}

impl Panes {
    pub fn any(&self) -> bool {
        !self.panes.is_empty()
    }

    /// Se ve la cuadrícula (y no un archivo).
    pub fn showing(&self) -> bool {
        self.any() && !self.files
    }

    /// Se abrió un archivo: pasa delante.
    pub fn show_files(&mut self) {
        self.files = true;
    }

    /// Los agentes se ven al lado de los archivos: ninguno queda detrás del otro.
    pub fn beside_files(&mut self) {
        self.files = false;
    }

    /// El comando del agente activo.
    pub fn current_command(&self) -> Option<&str> {
        let id = self.groups.layout().current()?;
        self.panes.get(&id).map(|p| p.agent.command.as_str())
    }

    /// Escribe `text` en el agente activo, como pegado y sin enviarlo (o enviándolo). Devuelve
    /// `false` si no hay ninguno abierto.
    pub fn type_into_current(&mut self, text: &str, submit: bool) -> bool {
        let Some(pane) = self
            .groups
            .layout()
            .current()
            .and_then(|id| self.panes.get_mut(&id))
        else {
            return false;
        };
        let session = pane.terminal.session();
        if submit {
            session.send_prompt(text);
        } else {
            session.type_bytes(format!("\x1b[200~{text}\x1b[201~").as_bytes());
            pane.terminal.focus();
            self.files = false;
        }
        true
    }

    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        self.showing() && self.panes.values().any(|p| p.terminal.focused(ctx))
    }

    pub fn set_hub(&mut self, hub: Option<Hub>) {
        self.hub = hub;
    }

    /// Lo toma al día; se llama cada fotograma.
    pub fn sync(&mut self) {
        self.view = self.hub.as_ref().map(Hub::view).unwrap_or_default();
    }

    /// Se está viendo ese agente y es el activo.
    pub fn is_current(&self, agent: &str) -> bool {
        self.showing() && self.groups.layout().current().map(agent_id).as_deref() == Some(agent)
    }

    /// Trae delante el agente con ese id del reparto.
    pub fn focus_agent(&mut self, agent: &str) {
        let found = self.panes.keys().copied().find(|&id| agent_id(id) == agent);
        if let Some(id) = found {
            self.select(id);
        }
    }

    pub fn open(&mut self, ctx: &egui::Context, cwd: &Path, agent: &Agent) {
        if let Err(e) = self.start(ctx, cwd, agent, None) {
            self.errors.push(e);
        }
    }

    /// Abre un agente con algo que se le pide desde la app y le deja el teclado.
    pub fn open_with_task(
        &mut self,
        ctx: &egui::Context,
        cwd: &Path,
        agent: &Agent,
        task: &str,
    ) -> Result<(), String> {
        self.start(ctx, cwd, agent, Some(task))?;
        self.give_focus();
        Ok(())
    }

    /// Abre el agente que pide otro, con su tarea y sin quitarle el teclado a nadie; devuelve el
    /// id con el que lo conoce el reparto.
    pub fn open_delegated(
        &mut self,
        ctx: &egui::Context,
        cwd: &Path,
        agent: &Agent,
        task: &str,
    ) -> Result<String, String> {
        let id = self.start(ctx, cwd, agent, Some(task))?;
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.terminal.keep_focus_elsewhere();
        }
        Ok(agent_id(id))
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        cwd: &Path,
        agent: &Agent,
        task: Option<&str>,
    ) -> Result<u32, String> {
        self.counter += 1;
        let id = self.counter;
        let launch = match &self.hub {
            Some(hub) => hub.launch(&agent_id(id), agent, task, cwd),
            None => launch::build(&agent.command, None, task, &agent.args, 0, Some(cwd)),
        };
        let terminal = Terminal::agent(ctx, cwd, format!("Agente {id}"), agent, &launch)?;
        if let Some(hub) = &self.hub {
            hub.register(&agent_id(id), agent, cwd, terminal.session());
            if let Some(task) = task {
                hub.deliver(&agent_id(id), &agent.command, task);
            }
        } else if let Some(task) = task {
            orchestra::type_task(terminal.session(), &agent.command, task, || true);
        }
        self.panes.insert(
            id,
            Pane {
                agent: agent.clone(),
                terminal,
                started: Instant::now(),
            },
        );
        self.groups.open(id);
        self.files = false;
        Ok(id)
    }

    fn close(&mut self, id: u32) {
        if let Some(hub) = &self.hub {
            hub.unregister(&agent_id(id));
        }
        self.panes.remove(&id); // al soltarse, la sesión mata su proceso
        self.groups.close(id);
        self.give_focus();
    }

    /// Cierra todos los agentes, al dejar el proyecto.
    pub fn close_all(&mut self) {
        let open: Vec<u32> = self.panes.keys().copied().collect();
        for id in open {
            self.close(id);
        }
        self.files = false;
    }

    fn give_focus(&mut self) {
        if let Some(pane) = self
            .groups
            .layout()
            .current()
            .and_then(|id| self.panes.get_mut(&id))
        {
            pane.terminal.focus();
        }
    }

    fn select(&mut self, id: u32) {
        self.groups.focus(id);
        self.files = false;
        self.give_focus();
    }

    /// Ctrl+1…6 reparte la vista, Ctrl+Av/Re Pág cambia de panel, Ctrl+Shift+W cierra el activo y
    /// Ctrl+W un hueco vacío. Van antes que la terminal, que si no se queda con las teclas.
    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        if !self.any() || ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let press = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        let numbers = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
        ];
        for (i, key) in numbers.into_iter().enumerate().take(MAX_VISIBLE) {
            if press(Modifiers::COMMAND, key) {
                self.groups.layout_mut().show_many(i + 1);
                self.files = false;
                self.give_focus();
            }
        }
        for (key, forward) in [(Key::PageDown, true), (Key::PageUp, false)] {
            if press(Modifiers::COMMAND, key)
                && let Some(id) = self.groups.neighbour(forward)
            {
                self.select(id);
            }
        }
        if self.files {
            return;
        }
        if keys::take(ctx, "closePanel") {
            if let Some(id) = self.groups.layout().current() {
                self.close(id);
            }
        } else if self.groups.layout().slots() > 0 && press(Modifiers::COMMAND, Key::W) {
            // Sin huecos, Ctrl+W sigue siendo de la terminal (borra una palabra).
            self.groups.layout_mut().close_slot();
        }
    }

    /// Cierra los que ya terminaron; se llama cada fotograma, se vean o no.
    pub fn poll(&mut self) {
        let done: Vec<u32> = self
            .panes
            .iter()
            .filter(|(_, p)| p.terminal.exited())
            .map(|(&id, _)| id)
            .collect();
        for id in done {
            if let Some(pane) = self.panes.get_mut(&id)
                && let Some(code) = pane.terminal.failure()
            {
                self.errors.push(tv(
                    "proc.exitCode",
                    &[("name", &pane.agent.name), ("code", &code.to_string())],
                ));
            }
            self.close(id);
        }
    }

    /// La fila de pestañas de los agentes; `files` es si hay archivos abiertos a los que volver.
    /// Ocupa el alto de arriba de `ui`.
    pub fn tabs(&mut self, ui: &mut Ui, files: bool) {
        let visible = if self.files {
            Vec::new()
        } else {
            self.groups.layout().visible()
        };
        // Con varios grupos la fila es la de los grupos. Con uno y la vista dividida no hay fila:
        // los ocultos van en la cabecera del primer panel.
        let grouped = self.groups.len() > 1;
        if !grouped && !self.files && visible.len() + self.groups.layout().slots() > 1 {
            return;
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), tab::BAR), Sense::hover());
        tab::bar(ui.painter(), row, tab::CARD_TOP);
        let mut pick = None;
        let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(row.left(), row.bottom() - tab::HEIGHT),
            pos2(row.right() - 10.0, row.bottom()),
        )));
        child.set_clip_rect(row.intersect(ui.clip_rect()));
        ScrollArea::horizontal()
            .id_salt("agent-tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut child, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let mut strip = tab::Strip::default();
                    if grouped {
                        for i in 0..self.groups.len() {
                            let selected = !self.files && i == self.groups.index();
                            if self.group_tab(ui, &mut strip, i, selected) {
                                pick = Some(Pick::Group(i));
                            }
                        }
                    }
                    let single = self.groups.layout().ids.iter().filter(|_| !grouped);
                    for &id in single {
                        let Some(pane) = self.panes.get(&id) else {
                            continue;
                        };
                        let marks = self.marks(id);
                        let width = if marks.any() { 250.0 } else { 170.0 };
                        let size = vec2(width, tab::HEIGHT);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        let active = visible.contains(&id);
                        let hovered = ui.rect_contains_pointer(rect);
                        strip.paint(ui.painter(), rect, SURFACE.get(), active, hovered);
                        if let Some(p) = title(ui, rect, id, pane, &marks, active, None) {
                            pick = Some(p);
                        }
                    }
                    if files && text_tab(ui, &mut strip, t("chat.files"), self.files) {
                        pick = Some(Pick::Files);
                    }
                });
            });
        self.apply(ui.ctx(), None, pick);
    }

    /// La cuadrícula, en todo el espacio que queda. `cwd` es donde se abre un agente en un hueco.
    pub fn grid(&mut self, ui: &mut Ui, cwd: &Path, files: bool) {
        let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let visible = self.groups.layout().visible();
        let count = visible.len() + self.groups.layout().slots();
        let cells = grid(area, count, GAP);
        // Solo se redondea lo que cae en una esquina de la tarjeta; con pestañas encima, las de
        // arriba no lo son.
        let top = area.top() <= ui.max_rect().top() + 0.5;
        let corners = |rect: Rect| {
            let at = |a: f32, b: f32| (a - b).abs() < 0.5;
            let (left, right) = (at(rect.left(), area.left()), at(rect.right(), area.right()));
            let (up, down) = (
                top && at(rect.top(), area.top()),
                at(rect.bottom(), area.bottom()),
            );
            let radius = |on: bool| if on { RADIUS } else { 0 };
            CornerRadius {
                nw: radius(left && up),
                ne: radius(right && up),
                sw: radius(left && down),
                se: radius(right && down),
            }
        };
        if count > 1 {
            // Asoma entre las celdas como separador.
            ui.painter().rect_filled(area, corners(area), LINE.get());
        }
        let current = self.groups.layout().current();
        // Con varios grupos arriba van sus pestañas: cada panel lleva cabecera aunque esté solo.
        let grouped = self.groups.len() > 1;
        let headed = count > 1 || grouped;
        let files = files && !grouped;
        let hidden: Vec<u32> = self
            .groups
            .layout()
            .ids
            .iter()
            .copied()
            .filter(|id| !visible.contains(id))
            .collect();
        let mut pick = None;
        let mut focused = None;
        for (i, &cell) in cells.iter().enumerate() {
            let child = |ui: &mut Ui, rect: Rect| {
                let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(("pane", i)));
                child.set_clip_rect(rect.intersect(ui.clip_rect()));
                child
            };
            if count > 1 {
                ui.painter()
                    .rect_filled(cell, corners(cell), TERMINAL.get());
            }
            let Some(&id) = visible.get(i) else {
                if let Some(agent) = slot(&mut child(ui, cell), cell, i) {
                    pick = Some(Pick::Open(agent));
                }
                continue;
            };
            let mut body = cell;
            if headed {
                let mut header = Rect::from_min_size(cell.min, vec2(cell.width(), HEADER));
                body.min.y = header.bottom();
                if i == 0 {
                    let extras = self.extras(ui, header, &hidden, files, &mut pick);
                    header.max.x -= extras;
                }
                let round = CornerRadius {
                    sw: 0,
                    se: 0,
                    ..corners(cell)
                };
                if let Some(pane) = self.panes.get(&id)
                    && let Some(p) = title(
                        ui,
                        header,
                        id,
                        pane,
                        &self.marks(id),
                        current == Some(id),
                        Some(round),
                    )
                {
                    pick = Some(p);
                }
            }
            let Some(pane) = self.panes.get_mut(&id) else {
                continue;
            };
            pane.terminal.corners = corners(body);
            pane.terminal.ui(&mut child(ui, body));
            if pane.terminal.focused(ui.ctx()) {
                focused = Some(id);
            }
        }
        // Al hacer clic en una terminal pasa a ser la activa.
        if let Some(id) = focused
            && current != Some(id)
        {
            self.groups.layout_mut().focus(id);
            ui.ctx().request_repaint();
        }
        self.apply(ui.ctx(), Some(cwd), pick);
    }

    fn marks(&self, id: u32) -> Marks {
        let agent = agent_id(id);
        let leader = self.view.leader.as_deref();
        Marks {
            mark: self.view.marks.get(&agent).cloned().unwrap_or_default(),
            leader: leader == Some(agent.as_str()),
            can_lead: leader.is_some_and(|l| l != agent),
        }
    }

    /// La pestaña de un grupo.
    fn group_tab(&self, ui: &mut Ui, strip: &mut tab::Strip, index: usize, selected: bool) -> bool {
        let label = tv("pane.group", &[("n", &(index + 1).to_string())]);
        text_tab(ui, strip, &label, selected)
    }

    /// Los agentes que no se ven (un icono cada uno) y «Archivos», al final de una cabecera.
    /// Devuelve el ancho que ocupan.
    fn extras(
        &self,
        ui: &mut Ui,
        header: Rect,
        hidden: &[u32],
        files: bool,
        pick: &mut Option<Pick>,
    ) -> f32 {
        let mut right = header.right() - 2.0;
        let mut button = |ui: &mut Ui, id: Id| {
            let rect = Rect::from_min_max(
                pos2(right - 22.0, header.top() + 1.0),
                pos2(right, header.bottom() - 1.0),
            );
            right = rect.left() - 2.0;
            let response = ui.interact(rect, id, Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, 5.0, overlay(18));
            }
            (rect, response)
        };
        if files {
            let (rect, response) = button(ui, Id::unique("agent-files"));
            if let Some(source) = icons::source("file", false, false, false) {
                egui::Image::new(source)
                    .paint_at(ui, Rect::from_center_size(rect.center(), vec2(14.0, 14.0)));
            }
            if response.on_hover_text(t("chat.files")).clicked() {
                *pick = Some(Pick::Files);
            }
        }
        for &id in hidden.iter().rev() {
            let Some(pane) = self.panes.get(&id) else {
                continue;
            };
            let (rect, response) = button(ui, Id::unique(("agent-hidden", id)));
            let square = Rect::from_center_size(rect.center(), vec2(14.0, 14.0));
            icon::paint(ui, square, &pane.agent.name, &pane.agent.command);
            let asking = self.marks(id).mark.asking;
            if asking || pane.terminal.busy() {
                let color = if asking { DANGER.get() } else { OK.get() };
                ui.painter()
                    .circle_filled(rect.right_top() + vec2(-3.0, 3.0), 3.0, color);
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
            if response.on_hover_text(&pane.agent.name).clicked() {
                *pick = Some(Pick::Focus(id));
            }
        }
        header.right() - right - 2.0
    }

    fn apply(&mut self, ctx: &egui::Context, cwd: Option<&Path>, pick: Option<Pick>) {
        match pick {
            Some(Pick::Group(i)) => {
                self.groups.show_group(i);
                self.files = false;
                self.give_focus();
            }
            Some(Pick::Focus(id)) => self.select(id),
            Some(Pick::Close(id)) => self.close(id),
            Some(Pick::Files) => self.files = true,
            Some(Pick::Lead(id)) => {
                if let Some(hub) = &self.hub {
                    hub.set_leader(&agent_id(id));
                    self.sync();
                }
            }
            Some(Pick::Open(agent)) => {
                if let Some(cwd) = cwd {
                    self.open(ctx, cwd, &agent);
                }
            }
            None => return,
        }
        ctx.request_repaint();
    }
}

/// El nombre de un panel para el reparto de tareas (`a1`, `a2`…).
fn agent_id(id: u32) -> String {
    format!("a{id}")
}

/// «5 min», «2 h 3 min»…; nada durante el primer minuto.
fn elapsed(time: Duration) -> String {
    match time.as_secs() / 60 {
        0 => String::new(),
        m if m < 60 => format!("{m} min"),
        m => format!("{} h {} min", m / 60, m % 60),
    }
}

/// Lo que el reparto marca en la pestaña de un agente.
struct Marks {
    mark: Mark,
    leader: bool,
    can_lead: bool,
}

impl Marks {
    fn any(&self) -> bool {
        self.leader || self.can_lead || self.mark != Mark::default()
    }
}

/// Una etiqueta redondeada que acaba en `right`; devuelve dónde empieza.
fn chip(ui: &Ui, key: Id, right: f32, y: f32, text: &str, color: Color32, tip: String) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(10.0), color);
    let size = galley.size() + vec2(12.0, 3.0);
    let rect = Rect::from_min_size(pos2(right - size.x, y - size.y / 2.0), size);
    ui.painter()
        .rect_filled(rect, size.y / 2.0, color.gamma_multiply(0.16));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    ui.interact(rect, key, Sense::hover()).on_hover_text(tip);
    rect.left() - 4.0
}

/// La bandera de «hacer líder».
fn flag(ui: &Ui, center: egui::Pos2, color: Color32) {
    let top = center + vec2(-3.5, -5.0);
    let stroke = Stroke::new(1.2, color);
    ui.painter()
        .line_segment([top, top + vec2(0.0, 10.0)], stroke);
    let cloth = Rect::from_min_size(top, vec2(7.5, 5.0));
    ui.painter().rect_filled(cloth, 0.0, color);
}

/// Una pestaña de solo texto; devuelve si se pulsó.
fn text_tab(ui: &mut Ui, strip: &mut tab::Strip, label: &str, selected: bool) -> bool {
    let color = if selected { TEXT.get() } else { MUTED.get() };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), color);
    let size = vec2(text.size().x + 28.0, tab::HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    strip.paint(
        ui.painter(),
        rect,
        SURFACE.get(),
        selected,
        response.hovered(),
    );
    ui.painter()
        .galley(rect.center() - text.size() / 2.0, text, color);
    response.clicked()
}

/// La pestaña de un agente: icono, nombre, si está trabajando, cuánto lleva, lo del reparto y
/// cerrar.
fn title(
    ui: &mut Ui,
    rect: Rect,
    id: u32,
    pane: &Pane,
    marks: &Marks,
    active: bool,
    header: Option<CornerRadius>,
) -> Option<Pick> {
    let key = Id::unique(("agent-tab", id, rect.top() as i32));
    let response = ui.interact(rect, key, Sense::click());
    let working_role = marks.mark.role.as_ref().is_some_and(|(_, w)| *w);
    // En la fila de pestañas el fondo ya está pintado; en la cabecera de un panel, no.
    let radius = header.unwrap_or_default();
    if active && header.is_some() {
        ui.painter().rect_filled(rect, radius, ACCENT_BG.get());
    } else if !active && working_role {
        ui.painter()
            .rect_filled(rect, radius, OK.get().gamma_multiply(0.1));
    } else if response.hovered() && header.is_some() {
        ui.painter().rect_filled(rect, radius, overlay(12));
    }
    let y = rect.center().y;
    let square = Rect::from_center_size(pos2(rect.left() + 17.0, y), vec2(14.0, 14.0));
    icon::paint(ui, square, &pane.agent.name, &pane.agent.command);

    let close = Rect::from_center_size(pos2(rect.right() - 14.0, y), vec2(16.0, 16.0));
    let x = ui.interact(close, key.with("close"), Sense::click());
    let color = if x.hovered() {
        DANGER.get()
    } else {
        MUTED.get()
    };
    ui.painter().text(
        close.center(),
        Align2::CENTER_CENTER,
        "×",
        FontId::proportional(14.0),
        color,
    );

    let open_for = elapsed(pane.started.elapsed());
    let time = ui.painter().text(
        pos2(close.left() - 4.0, y),
        Align2::RIGHT_CENTER,
        &open_for,
        FontId::proportional(10.0),
        MUTED.get(),
    );
    let mut right = time.left() - 6.0;
    let mut flagged = false;
    if marks.can_lead {
        let button = Rect::from_center_size(pos2(right - 8.0, y), vec2(16.0, 16.0));
        let b = ui.interact(button, key.with("lead"), Sense::click());
        let color = if b.hovered() {
            ui.painter().rect_filled(button, 4.0, LINE.get());
            ACCENT.get()
        } else {
            MUTED.get()
        };
        flag(ui, button.center(), color);
        flagged = b.on_hover_text(t("pane.makeLeader")).clicked();
        right = button.left() - 4.0;
    }
    if let Some((parent, name)) = &marks.mark.parent {
        let text = tv("pane.subOf", &[("name", name)]);
        let tip = tv("pane.openedBy", &[("title", parent)]);
        right = chip(ui, key.with("sub"), right, y, &text, ACCENT.get(), tip);
    }
    if marks.mark.inbox > 0 {
        let count = marks.mark.inbox.to_string();
        let text = format!("✉ {count}");
        let tip = tv("pane.inbox", &[("n", &count)]);
        right = chip(ui, key.with("inbox"), right, y, &text, ACCENT.get(), tip);
    }
    if marks.mark.asking {
        let (text, tip) = (t("pane.askingShort"), t("pane.asking").to_owned());
        right = chip(ui, key.with("asking"), right, y, text, DANGER.get(), tip);
    }
    if let Some((role, working)) = &marks.mark.role {
        let (color, key_text) = if *working {
            (OK.get(), "pane.roleWorking")
        } else {
            (MUTED.get(), "pane.roleIdle")
        };
        let tip = tv(key_text, &[("role", role)]);
        right = chip(ui, key.with("role"), right, y, role, color, tip);
    }
    if pane.terminal.busy() && !marks.mark.asking && !working_role {
        ui.painter()
            .circle_filled(pos2(right - 3.0, y), 3.0, OK.get());
        right -= 12.0;
        // Para que el punto se apague cuando deje de escribir.
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    } else {
        ui.ctx().request_repaint_after(Duration::from_secs(30));
    }
    let clip = Rect::from_min_max(
        pos2(square.right() + 6.0, rect.top()),
        pos2(right.max(square.right() + 6.0), rect.bottom()),
    );
    let name = if marks.leader {
        format!("{} · {}", pane.agent.name, t("pane.leader"))
    } else {
        pane.agent.name.clone()
    };
    ui.painter_at(clip).text(
        clip.left_center(),
        Align2::LEFT_CENTER,
        &name,
        FontId::proportional(12.0),
        if active { TEXT.get() } else { MUTED.get() },
    );
    if x.on_hover_text(t("pane.close")).clicked() {
        return Some(Pick::Close(id));
    }
    if flagged {
        return Some(Pick::Lead(id));
    }
    let response = if open_for.is_empty() {
        response
    } else {
        response.on_hover_text(tv("pane.openFor", &[("time", &open_for)]))
    };
    response.clicked().then_some(Pick::Focus(id))
}

/// Un hueco libre: el botón para elegir qué agente abrir en él.
fn slot(ui: &mut Ui, cell: Rect, index: usize) -> Option<Agent> {
    let rect = Rect::from_center_size(cell.center(), vec2(150.0_f32.min(cell.width()), 28.0));
    let text = egui::RichText::new(t("pane.chooseAgent"))
        .size(12.0)
        .color(ACCENT.get());
    let button = ui.put(rect, egui::Button::new(text));
    let list = Id::unique(("agent-slot", index));
    // Se buscan al pulsar, no en cada fotograma.
    if button.clicked() {
        let found = agents::detect();
        ui.data_mut(|d| d.insert_temp(list, found));
    }
    let mut chosen = None;
    egui::Popup::menu(&button).show(|ui| {
        ui.set_width(180.0);
        let found: Vec<Agent> = ui.data(|d| d.get_temp(list)).unwrap_or_default();
        if found.is_empty() {
            ui.label(t("ag.none"));
        }
        for agent in found {
            if menu::item(ui, &agent.name, None, true).clicked() {
                chosen = Some(agent);
            }
        }
    });
    chosen
}

#[cfg(test)]
#[path = "../../../../tests/widgets/layout/panes/mod.rs"]
mod tests;
