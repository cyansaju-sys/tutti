//! La lista de atajos. Los que se pueden cambiar: un clic y se pulsan las teclas nuevas.

use eframe::egui::{
    self, Align, Event, FontId, Key, Layout, Modifiers, RichText, ScrollArea, Ui, vec2,
};

use crate::functions::system::keybindings::{self, Conflict};
use crate::i18n::{t, tv};
use crate::ui::dialog;
use crate::ui::keys;
use crate::ui::theme::{ACCENT, DANGER, MUTED, TEXT, overlay};

enum Row {
    /// Teclas fijas y clave de lo que hacen. Las que empiezan por «key.» también se traducen.
    Fixed(&'static str, &'static str),
    /// Una orden de `keybindings::COMMANDS`.
    Command(&'static str),
}

use Row::{Command, Fixed};

const SECTIONS: [(&str, &[Row]); 4] = [
    (
        "sc.files",
        &[
            Command("save"),
            Command("closeTab"),
            Command("quickOpen"),
            Command("quickOpenAlt"),
            Command("goLine"),
            Command("toggleEdit"),
            Fixed("Ctrl + L", "sc.sendSelection"),
            Fixed("Ctrl + K  Ctrl + O", "sc.openFolder"),
            Fixed("key.ctrlSpace", "sc.complete"),
            Fixed("↑ ↓ · Enter / Tab · Esc", "sc.suggest"),
        ],
    ),
    (
        "sc.tree.title",
        &[
            Fixed("↑ ↓", "sc.move"),
            Fixed("Shift + ↑ ↓", "sc.extend"),
            Fixed("key.del", "sc.delete"),
        ],
    ),
    (
        "sc.panels",
        &[
            Command("openAgent"),
            Command("toggleTerminal"),
            Command("closePanel"),
            Command("toggleSidebar"),
            Command("tab:files"),
            Command("tab:search"),
            Command("replaceProject"),
            Command("tab:agents"),
            Command("tab:git"),
            Command("tab:tutti"),
            Command("tab:powers"),
        ],
    ),
    (
        "sc.general",
        &[
            Fixed("Ctrl + Shift + C", "sc.copyTerminal"),
            Fixed("Ctrl + V", "sc.pasteTerminal"),
            Command("quit"),
        ],
    ),
];

/// El atajo que se está eligiendo y por qué no valió lo último que se pulsó.
#[derive(Default, Clone)]
struct Listening {
    id: Option<&'static str>,
    problem: String,
}

/// Mientras se elige, las teclas son para esto: ni la app ni el diálogo las ven.
fn capture(ctx: &egui::Context, listening: &mut Listening) {
    let Some(id) = listening.id else {
        return;
    };
    let pressed = ctx.input_mut(|input| {
        let mut pressed: Option<(Key, Modifiers)> = None;
        input.events.retain(|event| match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                pressed = Some((*key, *modifiers));
                false
            }
            // Ctrl+C y Ctrl+V llegan como copiar y pegar.
            Event::Copy | Event::Cut | Event::Paste(_) | Event::Text(_) => false,
            _ => true,
        });
        pressed
    });
    let Some((key, modifiers)) = pressed else {
        return;
    };
    if key == Key::Escape {
        *listening = Listening::default();
        return;
    }
    let combo = keys::combo_of(key, modifiers);
    if !keybindings::assignable(&combo) {
        listening.problem = t("sc.invalid").into();
        return;
    }
    match keybindings::conflict(&combo, id, &keybindings::overrides()) {
        Some(Conflict::Reserved) => listening.problem = t("sc.reserved").into(),
        Some(Conflict::Taken(label)) => {
            listening.problem = tv("sc.taken", &[("action", t(label))]);
        }
        None => {
            keybindings::set(id, Some(&combo));
            *listening = Listening::default();
        }
    }
}

/// Devuelve si hay que cerrarlo.
pub fn show(ctx: &egui::Context) -> bool {
    let store = egui::Id::unique("shortcut-listening");
    let mut listening: Listening = ctx.data(|d| d.get_temp(store)).unwrap_or_default();
    capture(ctx, &mut listening);
    let height = (ctx.content_rect().height() * 0.6).max(200.0);
    let closed = dialog::show(ctx, "shortcuts", 560.0, Some(t("dlg.shortcuts")), |ui| {
        if !listening.problem.is_empty() {
            let problem = RichText::new(&listening.problem).size(11.0);
            ui.label(problem.color(DANGER.get()));
        }
        ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_height(height)
            .min_scrolled_height(height)
            .show(ui, |ui| list(ui, &mut listening));
    });
    if closed {
        listening = Listening::default();
    }
    keys::set_capturing(listening.id.is_some());
    ctx.data_mut(|d| d.insert_temp(store, listening));
    closed
}

fn kbd(keys: &str) -> RichText {
    RichText::new(keys)
        .font(FontId::monospace(11.0))
        .color(MUTED.get())
        .background_color(overlay(13))
}

fn line(ui: &mut Ui, what: &str, right: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 28.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(RichText::new(t(what)).size(12.0).color(TEXT.get()));
            ui.with_layout(Layout::right_to_left(Align::Center), right);
        },
    );
}

fn list(ui: &mut Ui, listening: &mut Listening) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let overrides = keybindings::overrides();
    for (title, rows) in SECTIONS {
        ui.add_space(10.0);
        ui.label(
            RichText::new(t(title).to_uppercase())
                .size(10.0)
                .color(MUTED.get()),
        );
        for row in rows {
            match *row {
                Fixed(keys, what) => line(ui, what, |ui| {
                    let keys = if keys.starts_with("key.") {
                        t(keys)
                    } else {
                        keys
                    };
                    ui.label(kbd(keys));
                }),
                Command(id) => {
                    let Some(command) = keybindings::COMMANDS.iter().find(|c| c.id == id) else {
                        continue;
                    };
                    line(ui, command.label, |ui| {
                        if listening.id == Some(command.id) {
                            let press = RichText::new(t("sc.press")).size(11.0);
                            ui.label(press.color(ACCENT.get()));
                            return;
                        }
                        let combo = keybindings::shown(keybindings::binding(id, &overrides));
                        let button = egui::Button::new(kbd(&combo)).frame(false);
                        if ui.add(button).on_hover_text(t("sc.editTip")).clicked() {
                            *listening = Listening {
                                id: Some(command.id),
                                problem: String::new(),
                            };
                        }
                        if overrides.contains_key(id) {
                            let reset = egui::Button::new("↺").frame(false);
                            if ui.add(reset).on_hover_text(t("sc.reset")).clicked() {
                                keybindings::set(command.id, None);
                            }
                        }
                    });
                }
            }
        }
    }
}
