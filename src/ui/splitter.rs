//! La raya entre dos secciones apiladas: se ve siempre; con las dos abiertas se arrastra para
//! repartir el alto y con doble clic vuelve al reparto de partida.

use eframe::egui::{CursorIcon, Id, Rect, Response, Sense, Stroke, Ui};

use crate::ui::theme::{ACCENT, LINE};

/// La raya sola, para cuando no hay alto que repartir.
pub fn line(ui: &Ui, rect: Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, LINE.get()),
    );
}

/// `rect` es la franja que se puede coger.
pub fn handle(ui: &mut Ui, rect: Rect, id: Id) -> Response {
    let response = ui
        .interact(rect, id, Sense::click_and_drag())
        .on_hover_and_drag_cursor(CursorIcon::ResizeVertical);
    if response.hovered() || response.dragged() {
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(2.0, ACCENT.get()),
        );
    } else {
        line(ui, rect);
    }
    response
}
