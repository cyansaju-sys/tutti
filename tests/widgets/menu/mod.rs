use super::*;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Shape};

/// Un fotograma; devuelve si el botón (arriba a la izquierda) se pintó resaltado.
fn frame(ctx: &egui::Context, events: Vec<Event>) -> bool {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| dropdown(ui, "Archivo", 200.0, |_| {}));
    output.textures_delta.clear();
    output.shapes.iter().any(
            |s| matches!(&s.shape, Shape::Rect(r) if r.fill == ACCENT_BG_DARK.get() && r.rect.top() < 20.0),
        )
}

fn click(ctx: &egui::Context, at: Pos2, items: &mut dyn FnMut(&mut Ui)) {
    let press = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for events in [
        vec![Event::PointerMoved(at)],
        vec![press(true)],
        vec![press(false)],
        Vec::new(),
        Vec::new(),
    ] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| dropdown(ui, "Archivo", 200.0, &mut *items));
        output.textures_delta.clear();
    }
}

#[test]
fn choosing_a_row_closes_the_menu_and_a_submenu_row_does_not() {
    let ctx = egui::Context::default();
    let mut chosen = false;
    let first = std::cell::Cell::new(Pos2::ZERO);
    let second = std::cell::Cell::new(Pos2::ZERO);
    let mut items = |ui: &mut Ui| {
        second.set(ui.cursor().min + vec2(40.0, 12.0));
        submenu(ui, "Más", 150.0, |ui| {
            item(ui, "Dentro", None, true);
        });
        let row = item(ui, "Elegir", None, true);
        first.set(row.rect.center());
        chosen |= row.clicked();
    };
    click(&ctx, egui::pos2(30.0, 10.0), &mut items);
    assert!(egui::Popup::is_any_open(&ctx));
    let (submenu_row, row) = (second.get(), first.get());
    click(&ctx, submenu_row, &mut items);
    assert!(egui::Popup::is_any_open(&ctx), "el submenú cerró el menú");
    click(&ctx, row, &mut items);
    assert!(chosen, "la fila no se pulsó");
    assert!(!egui::Popup::is_any_open(&ctx), "el menú siguió abierto");
}

/// Flechas para moverse, → para entrar al submenú, ← para salir y Enter para elegir.
#[test]
fn arrows_move_through_the_menu_and_its_submenu() {
    let ctx = egui::Context::default();
    let mut chosen = Vec::new();
    let highlighted = std::cell::Cell::new(0);
    let mut items = |ui: &mut Ui| {
        submenu(ui, "Más", 150.0, |ui| {
            for name in ["Uno", "Dos"] {
                if item(ui, name, None, true).clicked() {
                    chosen.push(name);
                }
            }
        });
        item(ui, "Apagada", None, false);
        if item(ui, "Elegir", None, true).clicked() {
            chosen.push("Elegir");
        }
    };
    let press = |keys: &[egui::Key], items: &mut dyn FnMut(&mut Ui)| {
        for &key in keys {
            // Tras la tecla, fotogramas de sobra para que termine la animación del menú.
            for pressed in std::iter::once(true).chain([false; 15]) {
                let events = if pressed {
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }]
                } else {
                    Vec::new()
                };
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                    events,
                    ..Default::default()
                };
                let mut output =
                    ctx.run_ui(input, |ui| dropdown(ui, "Archivo", 200.0, &mut *items));
                output.textures_delta.clear();
                let fill = ACCENT.get().gamma_multiply(0.3);
                highlighted.set(
                    output
                        .shapes
                        .iter()
                        .filter(|s| matches!(&s.shape, Shape::Rect(r) if r.fill == fill))
                        .count(),
                );
            }
        }
    };
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, Enter};
    click(&ctx, egui::pos2(30.0, 10.0), &mut items);
    // Abajo, derecha (entra), abajo y Enter: elige la segunda del submenú.
    press(&[ArrowDown, ArrowRight, ArrowDown], &mut items);
    assert_eq!(
        highlighted.get(),
        2,
        "la fila del submenú y la elegida dentro"
    );
    press(&[Enter], &mut items);
    click(&ctx, egui::pos2(30.0, 10.0), &mut items);
    // Entrar, salir con ← y bajar salta la apagada.
    press(&[ArrowDown, ArrowRight, ArrowLeft, ArrowDown], &mut items);
    assert_eq!(highlighted.get(), 1);
    press(&[Enter], &mut items);
    assert_eq!(chosen, ["Dos", "Elegir"]);
}

/// Enter sobre una fila con submenú entra en él; y el Enter que elige no le llega a nadie más
/// (si no, el diálogo recién abierto lo toma como respuesta).
#[test]
fn enter_opens_a_submenu_and_is_used_up_by_the_chosen_row() {
    let ctx = egui::Context::default();
    let mut chosen = Vec::new();
    let leaked = std::cell::Cell::new(false);
    let mut items = |ui: &mut Ui| {
        submenu(ui, "Más", 150.0, |ui| {
            for name in ["Uno", "Dos"] {
                if item(ui, name, None, true).clicked() {
                    chosen.push(name);
                }
            }
        });
        item(ui, "Otra", None, true);
    };
    click(&ctx, egui::pos2(30.0, 10.0), &mut items);
    for key in [
        egui::Key::ArrowDown,
        egui::Key::Enter,
        egui::Key::ArrowDown,
        egui::Key::Enter,
    ] {
        for pressed in std::iter::once(true).chain([false; 15]) {
            let events = pressed
                .then_some(Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .into_iter()
                .collect();
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let open = egui::Popup::is_any_open(ui.ctx());
                dropdown(ui, "Archivo", 200.0, &mut items);
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if open && enter && !egui::Popup::is_any_open(ui.ctx()) {
                    leaked.set(true);
                }
            });
            output.textures_delta.clear();
        }
    }
    assert_eq!(chosen, ["Dos"], "Enter no entró en el submenú");
    assert!(!leaked.get(), "el Enter siguió vivo tras elegir");
}

#[test]
fn the_button_stays_highlighted_while_its_menu_is_open() {
    let ctx = egui::Context::default();
    frame(&ctx, Vec::new());
    let at = egui::pos2(30.0, 10.0);
    let press = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(&ctx, vec![Event::PointerMoved(at)]);
    frame(&ctx, vec![press(true)]);
    frame(&ctx, vec![press(false)]);
    // Con el ratón lejos del botón.
    let away = vec![Event::PointerMoved(egui::pos2(100.0, 200.0))];
    frame(&ctx, away);
    let mut highlighted = false;
    for _ in 0..4 {
        highlighted = frame(&ctx, Vec::new());
    }
    assert!(egui::Popup::is_any_open(&ctx), "el menú no se abrió");
    assert!(highlighted, "el botón perdió el resaltado");
}
