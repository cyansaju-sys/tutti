use eframe::egui::{
    self, Align, Align2, FontId, Id, Layout, PointerButton, Rect, Sense, Stroke, StrokeKind,
    UiBuilder, ViewportCommand, pos2, vec2,
};

use crate::ui::theme::{BG, DANGER, MUTED, TEXT, overlay};
use crate::widgets::menu;

const LOGO_SVG: &str = include_str!("../../../assets/logo.svg");
const HEIGHT: f32 = 34.0;
const BUTTON_SIZE: egui::Vec2 = vec2(30.0, 22.0);

/// Lo que la barra le pide a la aplicación.
pub enum Action {
    OpenFolder,
    NewTerminal,
    ToggleTerminal,
}

#[derive(Clone, Copy)]
enum Icon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Barra de título al estilo de la app anterior: logo y menús a la izquierda,
/// nombre del proyecto centrado y los controles de ventana a la derecha.
pub fn show(ui: &mut egui::Ui, project: Option<&str>, terminal_open: bool) -> Option<Action> {
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    ui.painter().rect_filled(bar, 0.0, BG);

    // Zona de arrastre: toda la barra; lo demás se dibuja encima.
    let drag = ui.interact(bar, Id::unique("titlebar-drag"), Sense::click_and_drag());
    if drag.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    if let Some(name) = project {
        ui.painter().text(
            bar.center(),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(12.0),
            MUTED,
        );
    }

    let action = left(ui, &ctx, bar, terminal_open);
    controls(ui, &ctx, bar, maximized);
    action
}

/// Logo + menús «Archivo» y «Terminal».
fn left(ui: &mut egui::Ui, ctx: &egui::Context, bar: Rect, terminal_open: bool) -> Option<Action> {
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

    // Logo: el SVG de la app anterior, teñido como el resto de iconos de la barra.
    let logo = egui::Image::from_bytes(
        "bytes://logo.svg",
        LOGO_SVG.replace("#546376", "#ffffff").into_bytes(),
    )
    .fit_to_exact_size(vec2(16.0, 16.0))
    .tint(MUTED);
    row.add_sized([24.0, 24.0], logo);

    menu::dropdown(&mut row, "Archivo", 260.0, |ui| {
        menu::item(ui, "Nueva ventana", Some("Ctrl+Mayús+N"), false);
        if menu::item(ui, "Abrir carpeta…", Some("Ctrl+K Ctrl+O"), true).clicked() {
            action = Some(Action::OpenFolder);
        }
        menu::separator(ui);
        if menu::item(ui, "Cerrar ventana", Some("Alt+F4"), true).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if menu::item(ui, "Salir", Some("Ctrl+Q"), true).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    });
    menu::dropdown(&mut row, "Terminal", 220.0, |ui| {
        if menu::item(ui, "Nueva terminal", None, true).clicked() {
            action = Some(Action::NewTerminal);
        }
        menu::separator(ui);
        let label = if terminal_open {
            "Cerrar terminales"
        } else {
            "Abrir terminal"
        };
        if menu::item(ui, label, None, true).clicked() {
            action = Some(Action::ToggleTerminal);
        }
    });
    action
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
            if danger { DANGER } else { TEXT }
        } else {
            MUTED
        };
        if response.hovered() {
            let fill = if danger {
                DANGER.gamma_multiply(0.18)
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
            painter.rect_filled(front, 1.0, BG);
            painter.rect_stroke(front, 1.0, stroke, StrokeKind::Inside);
        }
        Icon::Close => {
            painter.line_segment([pos2(c.x - r, c.y - r), pos2(c.x + r, c.y + r)], stroke);
            painter.line_segment([pos2(c.x - r, c.y + r), pos2(c.x + r, c.y - r)], stroke);
        }
    }
}
