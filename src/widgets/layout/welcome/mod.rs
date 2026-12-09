//! La pantalla de bienvenida: lo que se ve en el centro sin nada abierto. Como la de la app
//! anterior, pero en una sola columna: acciones, agentes a un clic, proyectos recientes y atajos.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, FontId, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::functions::ai::agents::{self, Agent};
use crate::functions::system::storage;
use crate::i18n::{t, tv};
use crate::ui::theme::{ACCENT, ACCENT_BG, LINE, MUTED, PANEL, SURFACE, TEXT, overlay};
use crate::ui::{icons, tab};
use crate::widgets::features::agents::icon;
use crate::widgets::features::news;

const LOGO_SVG: &str = include_str!("../../../../assets/logo.svg");
const WIDTH: f32 = 600.0;
const TILE: f32 = 64.0;
const CHIP: f32 = 30.0;
const ROW: f32 = 40.0;
const GAP: f32 = 8.0;
const SHOWN_PROJECTS: usize = 5;
const SHOWN_AGENTS: usize = 5;
/// Cada cuánto se releen los recientes y los agentes instalados.
const REFRESH: Duration = Duration::from_secs(15);

/// Lo que la bienvenida le pide a la aplicación.
pub enum Event {
    OpenFolder,
    OpenFile,
    NewTerminal,
    OpenProject(PathBuf),
    OpenAgent(Agent),
    MoreAgents,
    News,
}

#[derive(Default)]
pub struct Welcome {
    recent: Vec<PathBuf>,
    agents: Vec<Agent>,
    loaded: Option<Instant>,
    all_projects: bool,
    /// Alto del contenido en el fotograma anterior, para centrarlo.
    height: f32,
}

impl Welcome {
    pub fn show(&mut self, ui: &mut Ui, project: Option<&Path>) -> Option<Event> {
        if self.loaded.is_none_or(|at| at.elapsed() > REFRESH) {
            self.recent = storage::recent_projects();
            self.agents = agents::detect();
            self.loaded = Some(Instant::now());
        }
        let mut event = None;
        tab(ui);
        let area = ui.available_rect_before_wrap();
        let mut child = ui.new_child(UiBuilder::new().max_rect(area));
        ScrollArea::vertical()
            .id_salt("welcome")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let width = WIDTH.min(ui.available_width() - 48.0).max(200.0);
                let top = ((area.height() - self.height) / 2.0).max(24.0);
                let left = ui.cursor().left() + ((ui.available_width() - width) / 2.0).max(0.0);
                let start = pos2(left, ui.cursor().top() + top);
                let column = Rect::from_min_size(start, vec2(width, f32::INFINITY));
                let inner = ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                    header(ui, project);
                    news_link(ui, &mut event);
                    actions(ui, project, &mut event);
                    self.agents(ui, &mut event);
                    self.projects(ui, project, &mut event);
                    shortcuts(ui);
                });
                let height = inner.response.rect.height();
                if (height - self.height).abs() > 0.5 {
                    self.height = height;
                    ui.ctx().request_repaint();
                }
                ui.add_space(24.0);
            });
        event
    }

    fn agents(&self, ui: &mut Ui, event: &mut Option<Event>) {
        title(ui, t("pane.terminalAgents"));
        ui.horizontal_wrapped(|ui| {
            for agent in self.agents.iter().take(SHOWN_AGENTS) {
                let response = chip(ui, &agent.name, Some(agent));
                if response
                    .on_hover_text(agent.path.display().to_string())
                    .clicked()
                {
                    *event = Some(Event::OpenAgent(agent.clone()));
                }
            }
            let more = if self.agents.is_empty() {
                t("pane.chooseAgent")
            } else {
                t("pane.moreAgents")
            };
            if chip(ui, more, None).clicked() {
                *event = Some(Event::MoreAgents);
            }
        });
    }

    fn projects(&mut self, ui: &mut Ui, project: Option<&Path>, event: &mut Option<Event>) {
        title(ui, t("pane.recent"));
        let recent: Vec<&PathBuf> = self
            .recent
            .iter()
            .filter(|p| Some(p.as_path()) != project)
            .collect();
        if recent.is_empty() {
            let text = egui::RichText::new(t("pane.projectsEmpty")).size(12.0);
            ui.label(text.color(MUTED.get()));
            return;
        }
        let shown = if self.all_projects {
            recent.len()
        } else {
            SHOWN_PROJECTS.min(recent.len())
        };
        let mut removed = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for path in &recent[..shown] {
                match project_row(ui, path) {
                    Some(true) => removed = Some((*path).clone()),
                    Some(false) => *event = Some(Event::OpenProject((*path).clone())),
                    None => {}
                }
            }
        });
        let hidden = recent.len().saturating_sub(SHOWN_PROJECTS);
        if hidden > 0 {
            let label = if self.all_projects {
                t("pane.showLess").to_owned()
            } else {
                tv("pane.showMore", &[("n", &hidden.to_string())])
            };
            let text = egui::RichText::new(label).size(11.0).color(ACCENT.get());
            if ui.add(egui::Button::new(text).frame(false)).clicked() {
                self.all_projects = !self.all_projects;
            }
        }
        if let Some(path) = removed {
            storage::remove_recent(&path);
            self.recent.retain(|p| *p != path);
        }
    }
}

pub fn logo_image() -> egui::Image<'static> {
    egui::Image::from_bytes(
        "bytes://logo.svg",
        LOGO_SVG.replace("#546376", "#ffffff").into_bytes(),
    )
    .tint(ACCENT.get())
}

/// Su pestaña, como las del editor pero sin ×: no se puede cerrar.
fn tab(ui: &mut Ui) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), tab::BAR), Sense::hover());
    tab::bar(ui.painter(), row, tab::CARD_TOP);
    let label = t("welcome.tab");
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), TEXT.get());
    let pill = Rect::from_min_size(
        pos2(row.left(), row.bottom() - tab::HEIGHT),
        vec2(galley.size().x + 40.0, tab::HEIGHT),
    );
    tab::Strip::default().paint(ui.painter(), pill, SURFACE.get(), true, false);
    let center = pos2(pill.left() + 15.0, pill.center().y);
    logo_image().paint_at(ui, Rect::from_center_size(center, vec2(14.0, 14.0)));
    let at = pos2(pill.left() + 28.0, pill.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, TEXT.get());
}

/// El logo, el nombre y, debajo, el proyecto abierto o una invitación a abrir uno.
fn header(ui: &mut Ui, project: Option<&Path>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.0), Sense::hover());
    let logo = Rect::from_center_size(pos2(rect.center().x, rect.top() + 24.0), vec2(44.0, 44.0));
    logo_image().paint_at(ui, logo);
    ui.painter().text(
        pos2(rect.center().x, logo.bottom() + 20.0),
        Align2::CENTER_CENTER,
        "Tutti",
        FontId::proportional(26.0),
        TEXT.get(),
    );
    let subtitle = match project.and_then(Path::file_name) {
        Some(name) => tv("welcome.project", &[("name", &name.to_string_lossy())]),
        None => t("welcome.noProject").to_owned(),
    };
    ui.painter().text(
        pos2(rect.center().x, logo.bottom() + 45.0),
        Align2::CENTER_CENTER,
        subtitle,
        FontId::proportional(12.5),
        MUTED.get(),
    );
}

/// La versión instalada: un clic abre sus novedades.
fn news_link(ui: &mut Ui, event: &mut Option<Event>) {
    ui.vertical_centered(|ui| {
        let text = RichText::new(news::title()).size(11.5).color(ACCENT.get());
        let link = ui.add(egui::Button::new(text).frame(false));
        if link.on_hover_text(t("title.news")).clicked() {
            *event = Some(Event::News);
        }
    });
}

/// Las acciones principales, en tarjetas del mismo ancho.
fn actions(ui: &mut Ui, project: Option<&Path>, event: &mut Option<Event>) {
    let mut tiles = vec![(
        egui::include_image!("../../../../assets/menu/new_folder.svg"),
        t("title.file.openFolder"),
        Event::OpenFolder,
    )];
    if project.is_some() {
        tiles.push((
            egui::include_image!("../../../../assets/menu/new_file.svg"),
            t("title.file.openFile"),
            Event::OpenFile,
        ));
    }
    tiles.push((
        egui::include_image!("../../../../assets/menu/terminal.svg"),
        t("title.newTerminal"),
        Event::NewTerminal,
    ));

    ui.add_space(12.0);
    let count = tiles.len() as f32;
    let width = (ui.available_width() - GAP * (count - 1.0)) / count;
    ui.horizontal(|ui| {
        for (source, label, chosen) in tiles {
            let (rect, response) = ui.allocate_exact_size(vec2(width, TILE), Sense::click());
            card(ui, rect, &response, label);
            let center = pos2(rect.center().x, rect.top() + 23.0);
            egui::Image::new(source)
                .tint(ACCENT.get())
                .paint_at(ui, Rect::from_center_size(center, vec2(18.0, 18.0)));
            ui.painter().text(
                pos2(rect.center().x, rect.bottom() - 17.0),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.0),
                TEXT.get(),
            );
            if response.clicked() {
                *event = Some(chosen);
            }
        }
    });
}

fn title(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    let text = egui::RichText::new(text).size(11.0).strong();
    ui.label(text.color(MUTED.get()));
}

/// El fondo de algo que se pulsa.
fn card(ui: &Ui, rect: Rect, response: &Response, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let hot = response.hovered() || response.has_focus();
    let (fill, border) = if hot {
        (ACCENT_BG.get(), ACCENT.get())
    } else {
        (PANEL.get(), LINE.get())
    };
    ui.painter().rect(
        rect,
        10.0,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
}

/// Un agente (con su logo) o, sin agente, el botón para ver los demás.
fn chip(ui: &mut Ui, label: &str, agent: Option<&Agent>) -> Response {
    let color = if agent.is_some() {
        TEXT.get()
    } else {
        ACCENT.get()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), color);
    let icon_space = if agent.is_some() { 22.0 } else { 0.0 };
    let size = vec2(galley.size().x + icon_space + 22.0, CHIP);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    card(ui, rect, &response, label);
    if let Some(agent) = agent {
        let center = pos2(rect.left() + 18.0, rect.center().y);
        let square = Rect::from_center_size(center, vec2(14.0, 14.0));
        icon::paint(ui, square, &agent.name, &agent.command);
    }
    let at = pos2(
        rect.left() + 11.0 + icon_space,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, color);
    response
}

/// Una fila de proyecto reciente: `Some(true)` si se pide quitarlo, `Some(false)` si abrirlo.
fn project_row(ui: &mut Ui, path: &Path) -> Option<bool> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    );
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let close =
        Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(20.0, 20.0));
    let remove = ui.interact(close, response.id.with("remove"), Sense::click());
    let hot = response.hovered() || remove.hovered();
    if hot {
        ui.painter().rect_filled(rect, 8.0, overlay(13));
    }
    if let Some(source) = icons::source(&name, true, false, false) {
        let center = pos2(rect.left() + 18.0, rect.center().y);
        egui::Image::new(source).paint_at(ui, Rect::from_center_size(center, vec2(16.0, 16.0)));
    }
    // La ruta se corta antes de llegar a la ×.
    let painter = ui
        .painter()
        .with_clip_rect(rect.with_max_x(close.left() - 6.0));
    painter.text(
        pos2(rect.left() + 36.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        &name,
        FontId::proportional(12.5),
        TEXT.get(),
    );
    painter.text(
        pos2(rect.left() + 36.0, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        path.display(),
        FontId::proportional(10.0),
        MUTED.get(),
    );
    if hot {
        if remove.hovered() {
            ui.painter().rect_filled(close, 5.0, overlay(26));
        }
        let color = if remove.hovered() {
            TEXT.get()
        } else {
            MUTED.get()
        };
        let stroke = Stroke::new(1.2, color);
        let c = close.center();
        for side in [-3.5, 3.5] {
            ui.painter()
                .line_segment([c + vec2(-3.5, -side), c + vec2(3.5, side)], stroke);
        }
    }
    if remove.on_hover_text(t("pane.removeRecent")).clicked() {
        return Some(true);
    }
    response
        .on_hover_text(path.display().to_string())
        .clicked()
        .then_some(false)
}

/// Los atajos que sirven desde aquí, de dos en dos.
fn shortcuts(ui: &mut Ui) {
    title(ui, t("pane.shortcuts"));
    let list = [
        (t("sc.openFolder"), "Ctrl+K Ctrl+O"),
        (t("sc.quickOpen"), "Ctrl+E"),
        (t("sc.searchProject"), "Ctrl+Shift+F"),
        (t("title.file.newWindow"), t("key.newWindow")),
    ];
    // En un área estrecha, de uno en uno.
    let per_row = if ui.available_width() < 480.0 { 1 } else { 2 };
    let spacing = 32.0;
    let width = (ui.available_width() - spacing * (per_row - 1) as f32) / per_row as f32;
    ui.spacing_mut().item_spacing = vec2(spacing, 2.0);
    for pair in list.chunks(per_row) {
        ui.horizontal(|ui| {
            for &(what, keys) in pair {
                shortcut(ui, width, what, keys);
            }
        });
    }
}

fn shortcut(ui: &mut Ui, width: f32, what: &str, keys: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    let galley = ui
        .painter()
        .layout_no_wrap(keys.to_owned(), FontId::monospace(10.5), TEXT.get());
    let key = Rect::from_min_max(
        pos2(rect.right() - galley.size().x - 12.0, rect.top() + 2.0),
        pos2(rect.right(), rect.bottom() - 2.0),
    );
    // Si no cabe todo, el texto se corta antes de la tecla.
    ui.painter()
        .with_clip_rect(rect.with_max_x(key.left() - 6.0))
        .text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            what,
            FontId::proportional(12.0),
            MUTED.get(),
        );
    ui.painter()
        .rect_stroke(key, 5.0, Stroke::new(1.0, LINE.get()), StrokeKind::Inside);
    let at = key.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, TEXT.get());
}

#[cfg(test)]
#[path = "../../../../tests/widgets/layout/welcome/mod.rs"]
mod tests;
