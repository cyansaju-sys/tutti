//! El diálogo de «buscar y elegir» (ramas, temas, abrir archivo): una tarjeta con el buscador
//! arriba y, debajo, una lista de filas bajas.

use eframe::egui::{
    self, Id, Key, Margin, Modifiers, Rect, Response, ScrollArea, Sense, Ui, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};

use crate::ui::theme::{ACCENT_BG, MUTED, TEXT};
use crate::ui::{dialog, input};

const WIDTH: f32 = 532.0;
/// Alto de una opción: el de una rama, con su título y su detalle.
const ROW: f32 = 36.0;
/// Alto de una opción de una sola línea (un archivo).
const SLIM: f32 = 28.0;
/// Alto de una acción de las que van encima de la lista («+ Crear nueva rama…»).
const ACTION: f32 = 24.0;
/// Desde el borde izquierdo de la fila: el centro del icono y el comienzo del texto.
pub const ICON_X: f32 = 16.0;
pub const TEXT_X: f32 = 32.0;

/// La tarjeta con su buscador. `add` recibe el campo, por si hay que darle el foco o mirar si se
/// pulsó Enter. Devuelve lo que dé `add` y si hay que cerrar (Esc o clic fuera).
pub fn show<R>(
    ctx: &egui::Context,
    id: &str,
    hint: &str,
    query: &mut String,
    add: impl FnOnce(&mut Ui, &mut String, Response) -> R,
) -> (R, bool) {
    let (result, closed, _) = show_with_action(ctx, id, hint, query, None, add);
    (result, closed)
}

/// Lo mismo, con un botón de papelera a la par del buscador (`action` es su ayuda). Devuelve además si se pulsó.
pub fn show_with_action<R>(
    ctx: &egui::Context,
    id: &str,
    hint: &str,
    query: &mut String,
    action: Option<&str>,
    add: impl FnOnce(&mut Ui, &mut String, Response) -> R,
) -> (R, bool, bool) {
    let mut pressed = false;
    let (result, closed) = dialog::frame(ctx, id, WIDTH, Margin::same(6), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let field_id = Id::unique((id, "query"));
        // El botón va al lado del campo sin meterlos en una fila: esta lo empujaría hacia abajo.
        const SIDE: f32 = 24.0;
        const GAP: f32 = 6.0;
        let mut field = input::single(query, hint).id(field_id);
        if action.is_some() {
            field = field.desired_width(ui.available_width() - SIDE - GAP);
        }
        let field = ui.add(field);
        if let Some(label) = action {
            // Un botón de icono, a la altura del centro del campo; el texto es su ayuda.
            let center = pos2(field.rect.right() + GAP + SIDE / 2.0, field.rect.center().y);
            let rect = Rect::from_center_size(center, vec2(SIDE, SIDE));
            let response = ui.interact(rect, field_id.with("action"), Sense::click());
            let color = if response.hovered() {
                ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
                TEXT.get()
            } else {
                MUTED.get()
            };
            egui::Image::new(egui::include_image!("../../assets/menu/delete.svg"))
                .tint(color)
                .paint_at(ui, Rect::from_center_size(center, vec2(15.0, 15.0)));
            pressed = response.on_hover_text(label).clicked();
        }
        add(ui, query, field)
    });
    (result, closed, pressed)
}

/// La lista desplazable de debajo del buscador, sin barra a la vista.
pub fn list<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    // El alto no puede depender del que tuvo la ventana: al filtrar encoge y, sin un mínimo, ya
    // no volvería a crecer.
    let tall = (ui.ctx().content_rect().height() * 0.65).min(360.0);
    ScrollArea::vertical()
        .max_height(tall)
        .min_scrolled_height(tall)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .show(ui, add)
        .inner
}

/// Una fila de la lista, ya con su fondo; el contenido lo pinta quien la pide. Sin `selected` se
/// resalta al pasar el ratón; con él, manda la selección (la que mueven las flechas).
pub fn row(ui: &mut Ui, selected: Option<bool>) -> (Rect, Response) {
    sized(ui, ROW, selected)
}

/// Como `row`, para lo que cabe en una línea.
pub fn slim_row(ui: &mut Ui, selected: Option<bool>) -> (Rect, Response) {
    sized(ui, SLIM, selected)
}

/// Una fila baja, para una acción: se resalta al pasar el ratón.
pub fn action_row(ui: &mut Ui) -> (Rect, Response) {
    sized(ui, ACTION, None)
}

fn sized(ui: &mut Ui, height: f32, selected: Option<bool>) -> (Rect, Response) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if selected.unwrap_or_else(|| response.hovered()) {
        ui.painter().rect_filled(rect, 5.0, ACCENT_BG.get());
    }
    (rect, response)
}

/// Las teclas que mueven la selección y eligen.
#[derive(Clone, Copy)]
pub struct Keys {
    pub down: bool,
    pub up: bool,
    pub enter: bool,
}

impl Keys {
    /// Se toman antes de dibujar, para que no las vea el buscador.
    pub fn take(ctx: &egui::Context) -> Self {
        ctx.input_mut(|i| Self {
            down: i.consume_key(Modifiers::NONE, Key::ArrowDown),
            up: i.consume_key(Modifiers::NONE, Key::ArrowUp),
            enter: i.consume_key(Modifiers::NONE, Key::Enter),
        })
    }

    pub fn moved(self) -> bool {
        self.down || self.up
    }

    /// La posición siguiente en una lista de `count`, dando la vuelta en los extremos.
    pub fn step(self, at: usize, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        let step = usize::from(self.down) as isize - usize::from(self.up) as isize;
        (at as isize + step).rem_euclid(count as isize) as usize
    }
}

#[cfg(test)]
#[path = "../../tests/ui/search_dialog.rs"]
mod tests;
