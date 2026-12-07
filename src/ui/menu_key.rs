//! La tecla de menú del teclado: abre el menú contextual como lo haría el botón derecho.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, RawInput};

/// Cambia la tecla por un clic derecho: en el cursor de texto o el control con el foco; sin foco,
/// en el elemento `marked` o donde esté el puntero. Con un menú abierto, lo cierra.
pub fn apply(ctx: &egui::Context, input: &mut RawInput, caret: Option<Pos2>, marked: Option<Pos2>) {
    if !take(&mut input.events) {
        return;
    }
    if egui::Popup::is_any_open(ctx) {
        egui::Popup::close_all(ctx);
        return;
    }
    let pointer = ctx.pointer_latest_pos();
    let focused = ctx
        .memory(|m| m.focused())
        .and_then(|id| ctx.read_response(id));
    let at = match focused.map(|r| r.interact_rect) {
        Some(rect) => Some(
            caret
                .filter(|p| rect.contains(*p))
                .or(pointer.filter(|p| rect.contains(*p)))
                .unwrap_or(rect.center()),
        ),
        None => marked.or(pointer),
    };
    if let Some(at) = at {
        click(&mut input.events, at, ctx.input(|i| i.modifiers));
    }
}

/// Quita la tecla de menú de los eventos y dice si se acaba de pulsar.
fn take(events: &mut Vec<Event>) -> bool {
    let mut pressed = false;
    events.retain(|event| match event {
        Event::Key {
            key: Key::Menu,
            pressed: down,
            repeat,
            ..
        } => {
            pressed |= *down && !*repeat;
            false
        }
        _ => true,
    });
    pressed
}

fn click(events: &mut Vec<Event>, pos: Pos2, modifiers: Modifiers) {
    events.push(Event::PointerMoved(pos));
    events.extend([true, false].map(|pressed| Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers,
    }));
}

#[cfg(test)]
#[path = "../../tests/ui/menu_key.rs"]
mod tests;
