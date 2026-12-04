//! Los agentes abiertos: una fila de pestañas y una cuadrícula de hasta 6 terminales a la vista.

mod layout;

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, CornerRadius, FontId, Id, Key, Modifiers, Rect, ScrollArea, Sense, Stroke, Ui,
    UiBuilder, pos2, vec2,
};

use crate::functions::agents::{self, Agent};
use crate::i18n::{t, tv};
use crate::ui::icons;
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, LINE, MUTED, OK, TERMINAL, TEXT, overlay};
use crate::widgets::agents::icon;
use crate::widgets::menu;
use crate::widgets::terminal::Terminal;
use layout::{Groups, MAX_VISIBLE, grid};

const ROW: f32 = 32.0;
const HEADER: f32 = 24.0;
/// El de la tarjeta que los contiene, menos su borde.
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
}

/// Lo que se pide desde las pestañas o desde un hueco.
enum Pick {
    Group(usize),
    Focus(u32),
    Close(u32),
    Open(Agent),
    Files,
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

    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        self.showing() && self.panes.values().any(|p| p.terminal.focused(ctx))
    }

    pub fn open(&mut self, ctx: &egui::Context, cwd: &Path, agent: &Agent) {
        self.counter += 1;
        match Terminal::agent(ctx, cwd, format!("Agente {}", self.counter), agent) {
            Ok(terminal) => {
                self.panes.insert(
                    self.counter,
                    Pane {
                        agent: agent.clone(),
                        terminal,
                        started: Instant::now(),
                    },
                );
                self.groups.open(self.counter);
                self.files = false;
            }
            Err(e) => self.errors.push(e),
        }
    }

    fn close(&mut self, id: u32) {
        self.panes.remove(&id); // al soltarse, la sesión mata su proceso
        self.groups.close(id);
        self.give_focus();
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
        if press(Modifiers::COMMAND | Modifiers::SHIFT, Key::W) {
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
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        ui.painter().hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, LINE.get()),
        );
        let mut pick = None;
        let mut child = ui.new_child(UiBuilder::new().max_rect(row.shrink2(vec2(6.0, 4.0))));
        child.set_clip_rect(row.intersect(ui.clip_rect()));
        ScrollArea::horizontal()
            .id_salt("agent-tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut child, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if grouped {
                        for i in 0..self.groups.len() {
                            let selected = !self.files && i == self.groups.index();
                            if self.group_tab(ui, i, selected) {
                                pick = Some(Pick::Group(i));
                            }
                        }
                    }
                    let single = self.groups.layout().ids.iter().filter(|_| !grouped);
                    for &id in single {
                        let Some(pane) = self.panes.get(&id) else {
                            continue;
                        };
                        let (rect, _) = ui.allocate_exact_size(vec2(170.0, 24.0), Sense::hover());
                        if let Some(p) = title(ui, rect, id, pane, visible.contains(&id), 6.0) {
                            pick = Some(p);
                        }
                    }
                    if files {
                        let text = egui::RichText::new(t("chat.files")).size(12.0);
                        let color = if self.files { TEXT.get() } else { MUTED.get() };
                        let button = egui::Button::new(text.color(color)).selected(self.files);
                        if ui.add(button).clicked() {
                            pick = Some(Pick::Files);
                        }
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
                    && let Some(p) = title(ui, header, id, pane, current == Some(id), round)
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

    /// La pestaña de un grupo.
    fn group_tab(&self, ui: &mut Ui, index: usize, selected: bool) -> bool {
        let label = tv("pane.group", &[("n", &(index + 1).to_string())]);
        let color = if selected { TEXT.get() } else { MUTED.get() };
        let text = ui
            .painter()
            .layout_no_wrap(label, FontId::proportional(12.0), color);
        let (rect, response) =
            ui.allocate_exact_size(vec2(text.size().x + 20.0, 24.0), Sense::click());
        if selected {
            ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 6.0, overlay(12));
        }
        ui.painter()
            .galley(rect.center() - text.size() / 2.0, text, color);
        response.clicked()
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
            if pane.terminal.busy() {
                ui.painter()
                    .circle_filled(rect.right_top() + vec2(-3.0, 3.0), 3.0, OK.get());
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

/// «5 min», «2 h 3 min»…; nada durante el primer minuto.
fn elapsed(time: Duration) -> String {
    match time.as_secs() / 60 {
        0 => String::new(),
        m if m < 60 => format!("{m} min"),
        m => format!("{} h {} min", m / 60, m % 60),
    }
}

/// La pestaña de un agente: icono, nombre, si está trabajando, cuánto lleva y cerrar.
fn title(
    ui: &mut Ui,
    rect: Rect,
    id: u32,
    pane: &Pane,
    active: bool,
    radius: impl Into<CornerRadius>,
) -> Option<Pick> {
    let radius = radius.into();
    let key = Id::unique(("agent-tab", id, rect.top() as i32));
    let response = ui.interact(rect, key, Sense::click());
    if active {
        ui.painter().rect_filled(rect, radius, ACCENT_BG.get());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, overlay(12));
    }
    let y = rect.center().y;
    let square = Rect::from_center_size(pos2(rect.left() + 14.0, y), vec2(14.0, 14.0));
    icon::paint(ui, square, &pane.agent.name, &pane.agent.command);

    let close = Rect::from_center_size(pos2(rect.right() - 11.0, y), vec2(16.0, 16.0));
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
    if pane.terminal.busy() {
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
        pos2(right, rect.bottom()),
    );
    ui.painter_at(clip).text(
        clip.left_center(),
        Align2::LEFT_CENTER,
        &pane.agent.name,
        FontId::proportional(12.0),
        if active { TEXT.get() } else { MUTED.get() },
    );
    if x.on_hover_text(t("pane.close")).clicked() {
        return Some(Pick::Close(id));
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
mod tests {
    use super::*;

    #[test]
    fn agents_run_side_by_side_and_leave_when_they_finish() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        crate::ui::theme::apply(&ctx);
        let agent = |script: &str| Agent {
            name: "Mío".into(),
            command: "mio".into(),
            path: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            custom: true,
        };
        let mut panes = Panes::default();
        let root = Path::new("/");
        panes.open(&ctx, root, &agent("sleep 20"));
        panes.open(&ctx, root, &agent("exit 3"));
        assert_eq!(panes.groups.layout().visible(), [1, 2]);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            panes.tabs(ui, true);
            panes.grid(ui, root, true);
        });
        output.textures_delta.clear();
        let limit = Instant::now() + Duration::from_secs(5);
        while panes.panes.len() > 1 && Instant::now() < limit {
            std::thread::yield_now();
            panes.poll();
        }
        assert_eq!(panes.groups.layout().visible(), [1]);
        assert_eq!(panes.take_errors().len(), 1);
        panes.close(1);
        assert!(!panes.any());
    }
}
