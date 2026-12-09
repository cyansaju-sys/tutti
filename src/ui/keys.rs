//! Lo que une los atajos (`functions::system::keybindings`) con el teclado de egui.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{Context, Event, Key, Modifiers};

use crate::functions::system::keybindings;

/// Mientras se elige un atajo nuevo, la app no atiende los que ya hay.
static CAPTURING: AtomicBool = AtomicBool::new(false);

pub fn set_capturing(on: bool) {
    CAPTURING.store(on, Ordering::Relaxed);
}

/// El nombre de la tecla, como lo escribía la app anterior.
fn key_name(key: Key) -> &'static str {
    match key {
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::Space => "Space",
        other => other.symbol_or_name(),
    }
}

/// Las teclas pulsadas como «Ctrl+Shift+P».
pub fn combo_of(key: Key, modifiers: Modifiers) -> String {
    let parts = [
        (modifiers.command || modifiers.ctrl).then_some("Ctrl"),
        modifiers.alt.then_some("Alt"),
        modifiers.shift.then_some("Shift"),
        Some(key_name(key)),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join("+")
}

/// ¿Se pulsó el atajo de esa orden? Con las mismas teclas exactamente; se lo queda.
pub fn take(ctx: &Context, id: &str) -> bool {
    if CAPTURING.load(Ordering::Relaxed) {
        return false;
    }
    let wanted = keybindings::current(id);
    ctx.input_mut(|input| {
        let found = input.events.iter().position(|event| {
            matches!(event, Event::Key { key, pressed: true, modifiers, .. }
                if combo_of(*key, *modifiers) == wanted)
        });
        found.map(|i| input.events.remove(i)).is_some()
    })
}

/// El atajo de una orden, para enseñarlo en un menú.
pub fn label(id: &str) -> String {
    keybindings::shown(&keybindings::current(id))
}

#[cfg(test)]
#[path = "../../tests/ui/keys.rs"]
mod tests;
