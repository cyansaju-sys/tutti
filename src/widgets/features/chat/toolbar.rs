//! La barrita flotante: Archivos, Cambios, terminal y la salida al modo normal. Flota sobre el chat, el editor y la terminal,
//! sin pasar a las barras laterales: se arrastra por el asa y se queda donde se suelte.

use eframe::egui::{
    self, Area, CursorIcon, Frame, Id, ImageSource, Margin, Order, Rect, Sense, Stroke, Ui, Vec2,
    pos2, vec2,
};

use crate::functions::system::storage;
use crate::i18n::t;
use crate::ui::theme::{ACCENT, BG, LINE, MUTED, PANEL, TEXT, overlay};

const KEY: &str = "tutti.hub.toolbar.window";
const BUTTON: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Files,
    Changes,
    Terminal,
    /// Salir del modo chat.
    Normal,
}

/// Qué botones se ven marcados.
#[derive(Clone, Copy, Default)]
pub struct State {
    pub files: bool,
    pub changes: bool,
    pub terminal: bool,
}

pub struct Toolbar {
    /// La distancia a la esquina de arriba a la derecha de la zona central; `None` mientras no se
    /// haya movido: entonces va en la esquina del chat.
    offset: Option<Vec2>,
    size: Vec2,
}

impl Default for Toolbar {
    fn default() -> Self {
        let offset = storage::get(KEY).and_then(|v| {
            let (right, top) = v.split_once(',')?;
            Some(vec2(right.parse().ok()?, top.parse().ok()?))
        });
        Self {
            offset,
            size: vec2(36.0, 140.0),
        }
    }
}

/// Que no se salga de la zona central.
fn clamp(offset: Vec2, size: Vec2, area: Vec2) -> Vec2 {
    let max = (area - size - vec2(4.0, 4.0)).max(vec2(4.0, 4.0));
    offset.max(vec2(4.0, 4.0)).min(max)
}

fn button(ui: &mut Ui, icon: ImageSource<'static>, tip: &str, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
    let color = if on {
        ui.painter()
            .circle_filled(rect.center(), BUTTON / 2.0, ACCENT.get());
        BG.get()
    } else if response.hovered() {
        ui.painter()
            .circle_filled(rect.center(), BUTTON / 2.0, overlay(25));
        TEXT.get()
    } else {
        MUTED.get()
    };
    egui::Image::new(icon)
        .tint(color)
        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
    response.on_hover_text(tip).clicked()
}

impl Toolbar {
    /// Se mueve dentro de `area`; sin moverla aún, va en la esquina de `home`. Devuelve lo pulsado.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        area: Rect,
        home: Rect,
        state: State,
    ) -> Option<Tool> {
        let corner = vec2(area.right() - home.right(), home.top() - area.top()) + vec2(10.0, 10.0);
        let offset = clamp(self.offset.unwrap_or(corner), self.size, area.size());
        let at = pos2(area.right() - offset.x - self.size.x, area.top() + offset.y);
        let mut chosen = None;
        let shown = Area::new(Id::unique("chat-toolbar"))
            .order(Order::Middle)
            .fixed_pos(at)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(PANEL.get())
                    .stroke(Stroke::new(1.0, LINE.get()))
                    .corner_radius(18.0)
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                        ui.set_width(BUTTON);
                        self.handle(ui, area, offset);
                        let icon = egui::include_image!("../../../../assets/menu/folder.svg");
                        if button(ui, icon, t("hub.files"), state.files) {
                            chosen = Some(Tool::Files);
                        }
                        let icon = egui::include_image!("../../../../assets/sidebar/git.svg");
                        if button(ui, icon, t("hub.changes"), state.changes) {
                            chosen = Some(Tool::Changes);
                        }
                        let (line, _) = ui.allocate_exact_size(vec2(BUTTON, 1.0), Sense::hover());
                        ui.painter().hline(
                            line.x_range().shrink(8.0),
                            line.center().y,
                            (1.0, LINE.get()),
                        );
                        let icon = egui::include_image!("../../../../assets/menu/terminal.svg");
                        if button(ui, icon, t("hub.terminal"), state.terminal) {
                            chosen = Some(Tool::Terminal);
                        }
                        let icon = egui::include_image!("../../../../assets/menu/code.svg");
                        if button(ui, icon, t("hub.normalMode"), false) {
                            chosen = Some(Tool::Normal);
                        }
                    });
            });
        let size = shown.response.rect.size();
        if size != self.size {
            self.size = size;
            ctx.request_repaint();
        }
        chosen
    }

    /// El asa: se arrastra y, al soltar, se recuerda dónde quedó.
    fn handle(&mut self, ui: &mut Ui, area: Rect, offset: Vec2) {
        let (rect, response) = ui.allocate_exact_size(vec2(BUTTON, 14.0), Sense::drag());
        let color = if response.hovered() || response.dragged() {
            TEXT.get()
        } else {
            MUTED.get()
        };
        egui::Image::new(egui::include_image!("../../../../assets/menu/drag.svg"))
            .tint(color)
            .rotate(std::f32::consts::FRAC_PI_2, vec2(0.5, 0.5))
            .paint_at(ui, Rect::from_center_size(rect.center(), vec2(13.0, 13.0)));
        if response.dragged() {
            let delta = response.drag_delta();
            let moved = offset + vec2(-delta.x, delta.y);
            self.offset = Some(clamp(moved, self.size, area.size()));
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        if response.drag_stopped()
            && let Some(at) = self.offset
        {
            storage::set(KEY, &format!("{},{}", at.x, at.y));
        }
        response
            .on_hover_cursor(CursorIcon::Grab)
            .on_hover_text(t("hub.moveBar"));
    }
}

#[cfg(test)]
#[path = "../../../../tests/widgets/features/chat/toolbar.rs"]
mod tests;
