use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Id, Layout, PointerButton, Rect, Sense, Stroke,
    StrokeKind, UiBuilder, ViewportCommand, pos2, vec2,
};

use crate::functions::{system::storage, system::update};
use crate::i18n::{t, tv};
use crate::ui::keys;
use crate::ui::theme::{self, BG, DANGER, MUTED, TEXT, overlay};
use crate::widgets::layout::menu;

const HEIGHT: f32 = 36.0;
const BUTTON_SIZE: egui::Vec2 = vec2(30.0, 26.0);

/// Lo que la barra le pide a la aplicación.
pub enum Action {
    NewWindow,
    OpenFile,
    OpenFolder,
    OpenRecent(PathBuf),
    Save,
    SaveAll,
    Revert,
    CloseEditor,
    CloseFolder,
    NewTerminal,
    OpenTerminal,
    CloseTerminals,
    AgentMode,
    /// El botón de actualizar, en la fase en que esté.
    Update,
    /// El proyecto abierto antes o después («<» y «>»).
    Back,
    Forward,
}

/// Lo que los menús necesitan saber para enseñar cada opción.
pub struct State<'a> {
    pub project: Option<&'a Path>,
    /// Delante hay una pestaña, y si es un archivo de texto.
    pub has_tab: bool,
    pub text_file: bool,
    pub unsaved: bool,
    pub terminals: bool,
    pub agent_mode: bool,
    /// Hay proyectos a los que volver atrás o adelante.
    pub back: bool,
    pub forward: bool,
    pub update: &'a update::State,
    /// La versión nueva se puede instalar sola.
    pub can_install: bool,
}

#[derive(Clone, Copy)]
enum Icon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Barra de título al estilo de la app anterior: menús a la izquierda,
/// nombre del proyecto centrado y los controles de ventana a la derecha.
pub fn show(ui: &mut egui::Ui, state: &State) -> Option<Action> {
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

    // Sin el espacio que egui deja tras cada elemento: las secciones empiezan donde acaba la barra.
    let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    ui.spacing_mut().item_spacing.y = spacing;
    let radius = theme::window_radius(&ctx);
    let top = CornerRadius {
        nw: radius,
        ne: radius,
        ..CornerRadius::ZERO
    };
    ui.painter().rect_filled(bar, top, BG.get());

    // Zona de arrastre: toda la barra; lo demás se dibuja encima.
    let drag = ui.interact(bar, Id::unique("titlebar-drag"), Sense::click_and_drag());
    if drag.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    let name = state.project.and_then(Path::file_name);
    let name = name.map(|n| {
        ui.painter().text(
            bar.center(),
            Align2::CENTER_CENTER,
            n.to_string_lossy(),
            FontId::proportional(14.0),
            MUTED.get(),
        )
    });

    let mut action = left(ui, &ctx, bar, state);
    // Junto al nombre del proyecto, a su izquierda.
    if let Some(name) = name {
        action = arrows(ui, name.left() - 10.0, bar, state).or(action);
    }
    if update_button(ui, bar, state) {
        action = Some(Action::Update);
    }
    controls(ui, &ctx, bar, maximized);
    action
}

/// «<» y «>»: acaban en `right`. Apagadas cuando no hay adónde ir.
fn arrows(ui: &mut egui::Ui, right: f32, bar: Rect, state: &State) -> Option<Action> {
    let size = vec2(24.0, 22.0);
    let both = [
        (Action::Forward, state.forward, 1.0, "title.forward"),
        (Action::Back, state.back, -1.0, "title.back"),
    ];
    let mut action = None;
    let mut edge = right;
    for (chosen, enabled, side, tip) in both {
        let rect = Rect::from_min_size(pos2(edge - size.x, bar.center().y - size.y / 2.0), size);
        edge = rect.left() - 2.0;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui
            .interact(rect, Id::unique(("titlebar", tip)), sense)
            .on_hover_text(t(tip));
        let mut color = MUTED.get();
        if !enabled {
            color = color.gamma_multiply(0.4);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 5.0, theme::overlay(18));
            color = theme::TEXT.get();
        }
        let c = rect.center();
        let tip_x = c.x + 2.5 * side;
        let end_x = c.x - 2.5 * side;
        let stroke = Stroke::new(1.4, color);
        ui.painter()
            .line_segment([pos2(end_x, c.y - 4.5), pos2(tip_x, c.y)], stroke);
        ui.painter()
            .line_segment([pos2(tip_x, c.y), pos2(end_x, c.y + 4.5)], stroke);
        if response.clicked() {
            action = Some(chosen);
        }
    }
    action
}

/// Logo + menús «Archivo» y «Terminal».
fn left(ui: &mut egui::Ui, ctx: &egui::Context, bar: Rect, state: &State) -> Option<Action> {
    let mut action = None;
    let area = Rect::from_min_max(
        pos2(bar.left() + 12.0, bar.top()),
        pos2(bar.center().x, bar.bottom()),
    );
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(area)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 1.0;
    row.spacing_mut().button_padding = vec2(6.0, 2.0);

    let color = if state.agent_mode {
        theme::ACCENT.get()
    } else {
        MUTED.get()
    };
    let mode = egui::RichText::new(t("ed.fullWidth.t"))
        .size(12.0)
        .color(color);
    if row.selectable_label(state.agent_mode, mode).clicked() {
        action = Some(Action::AgentMode);
    }
    menu::dropdown(&mut row, t("title.file.file"), 260.0, |ui| {
        file_menu(ui, ctx, state, &mut action);
    });
    menu::dropdown(&mut row, t("title.terminal"), 220.0, |ui| {
        if menu::item(ui, t("title.newTerminal"), None, true).clicked() {
            action = Some(Action::NewTerminal);
        }
        menu::separator(ui);
        let (label, chosen) = if state.terminals {
            (t("title.closeTerminals"), Action::CloseTerminals)
        } else {
            (t("title.openTerminal"), Action::OpenTerminal)
        };
        if menu::item(ui, label, None, true).clicked() {
            action = Some(chosen);
        }
    });
    action
}

/// Una fila del menú que, al pulsarla, pide algo a la aplicación.
fn entry(
    ui: &mut egui::Ui,
    label: &str,
    shortcut: Option<&str>,
    chosen: Action,
    action: &mut Option<Action>,
) {
    if menu::item(ui, label, shortcut, true).clicked() {
        *action = Some(chosen);
    }
}

/// El menú «Archivo» de la app anterior; los atajos que enseña funcionan.
fn file_menu(ui: &mut egui::Ui, ctx: &egui::Context, state: &State, action: &mut Option<Action>) {
    entry(
        ui,
        t("title.file.newWindow"),
        None,
        Action::NewWindow,
        action,
    );
    menu::separator(ui);
    if state.project.is_some() {
        entry(
            ui,
            t("title.file.openFile"),
            Some(&keys::label("quickOpen")),
            Action::OpenFile,
            action,
        );
    }
    entry(
        ui,
        t("title.file.openFolder"),
        Some("Ctrl+K Ctrl+O"),
        Action::OpenFolder,
        action,
    );
    menu::submenu(ui, t("title.file.openRecent"), 220.0, |ui| {
        let mut projects = storage::recent_projects();
        projects.retain(|p| Some(p.as_path()) != state.project);
        if projects.is_empty() {
            menu::item(ui, t("title.file.noRecent"), None, false);
        }
        for project in projects {
            let name = project
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| project.display().to_string());
            let response = menu::item(ui, &name, None, true);
            if response.clicked() {
                *action = Some(Action::OpenRecent(project.clone()));
            }
            response.on_hover_text(project.display().to_string());
        }
    });

    if state.text_file || state.unsaved {
        menu::separator(ui);
    }
    if state.text_file {
        entry(
            ui,
            t("title.file.save"),
            Some(&keys::label("save")),
            Action::Save,
            action,
        );
    }
    if state.unsaved {
        entry(ui, t("title.file.saveAll"), None, Action::SaveAll, action);
    }
    if state.text_file {
        entry(ui, t("title.file.revert"), None, Action::Revert, action);
    }

    menu::separator(ui);
    if state.has_tab {
        entry(
            ui,
            t("title.file.closeEditor"),
            Some(&keys::label("closeTab")),
            Action::CloseEditor,
            action,
        );
    }
    if state.project.is_some() {
        entry(
            ui,
            t("title.file.closeFolder"),
            None,
            Action::CloseFolder,
            action,
        );
    }
    if menu::item(ui, t("title.file.closeWindow"), Some("Alt+F4"), true).clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    if menu::item(ui, t("title.file.exit"), Some(&keys::label("quit")), true).clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

/// A la izquierda de los controles de ventana: solo aparece cuando hay una versión nueva (o mientras
/// se descarga). Devuelve `true` si se pulsa.
fn update_button(ui: &mut egui::Ui, bar: Rect, state: &State) -> bool {
    let (label, tip, fill, color) = match state.update {
        update::State::Idle => return false,
        update::State::Available(offer) => {
            let (key, tip) = if state.can_install {
                ("title.updateTo", "title.updateInstall")
            } else {
                ("title.newVersion", "title.updateOpen")
            };
            let label = tv(key, &[("v", &offer.version)]);
            (label, t(tip), theme::ACCENT.get(), BG.get())
        }
        update::State::Downloading(percent) => {
            let label = tv("title.downloading", &[("percent", &percent.to_string())]);
            (label, "", theme::ACCENT_BG.get(), theme::ACCENT.get())
        }
        update::State::Ready => {
            let label = t("title.restartNow").to_owned();
            (label, "", theme::ACCENT.get(), BG.get())
        }
        update::State::Error(error) => {
            let label = t("title.retryUpdate").to_owned();
            let fill = DANGER.get().gamma_multiply(0.15);
            (label, error.as_str(), fill, DANGER.get())
        }
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label, FontId::proportional(11.0), color);
    // Tras los tres controles de ventana.
    let right = bar.right() - 4.0 - 3.0 * (BUTTON_SIZE.x + 2.0) - 6.0;
    let size = vec2(galley.size().x + 26.0, 22.0);
    let rect = Rect::from_min_size(pos2(right - size.x, bar.center().y - 11.0), size);
    let response = ui.interact(rect, Id::unique("titlebar-update"), Sense::click());
    ui.painter().rect_filled(rect, 5.0, fill);
    if response.hovered() {
        ui.painter().rect_filled(rect, 5.0, overlay(26));
    }
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, color);
    let response = if tip.is_empty() {
        response
    } else {
        response.on_hover_text(tip)
    };
    response.clicked()
}

/// Minimizar, maximizar/restaurar y cerrar.
fn controls(ui: &mut egui::Ui, ctx: &egui::Context, bar: Rect, maximized: bool) {
    let mut x = bar.right() - 4.0;
    for (icon, id) in [
        (Icon::Close, "close"),
        (
            if maximized {
                Icon::Restore
            } else {
                Icon::Maximize
            },
            "maximize",
        ),
        (Icon::Minimize, "minimize"),
    ] {
        x -= BUTTON_SIZE.x;
        let rect = Rect::from_min_size(pos2(x, bar.center().y - BUTTON_SIZE.y / 2.0), BUTTON_SIZE);
        x -= 2.0;

        let response = ui.interact(rect, Id::unique(id), Sense::click());
        let danger = matches!(icon, Icon::Close);
        let color = if response.hovered() {
            if danger { DANGER.get() } else { TEXT.get() }
        } else {
            MUTED.get()
        };
        if response.hovered() {
            let fill = if danger {
                DANGER.get().gamma_multiply(0.18)
            } else {
                overlay(26)
            };
            ui.painter().rect_filled(rect, 4.0, fill);
        }
        paint_icon(ui.painter(), rect, icon, color);

        if response.clicked() {
            match icon {
                Icon::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
                Icon::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                Icon::Maximize | Icon::Restore => {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized))
                }
            }
        }
    }
}

fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: egui::Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.3, color);
    let r = 4.5;
    match icon {
        Icon::Minimize => {
            painter.line_segment([pos2(c.x - r, c.y + 2.0), pos2(c.x + r, c.y + 2.0)], stroke);
        }
        Icon::Maximize => {
            painter.rect_stroke(
                Rect::from_center_size(c, vec2(r * 2.0, r * 2.0)),
                1.0,
                stroke,
                StrokeKind::Inside,
            );
        }
        Icon::Restore => {
            let back = Rect::from_center_size(c + vec2(1.5, -1.5), vec2(r * 1.7, r * 1.7));
            let front = Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(r * 1.7, r * 1.7));
            painter.rect_stroke(back, 1.0, stroke, StrokeKind::Inside);
            painter.rect_filled(front, 1.0, BG.get());
            painter.rect_stroke(front, 1.0, stroke, StrokeKind::Inside);
        }
        Icon::Close => {
            painter.line_segment([pos2(c.x - r, c.y - r), pos2(c.x + r, c.y + r)], stroke);
            painter.line_segment([pos2(c.x - r, c.y + r), pos2(c.x + r, c.y - r)], stroke);
        }
    }
}
