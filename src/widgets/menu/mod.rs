use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, ImageSource, Rect, Response, Sense, Stroke,
    Ui, UiKind, vec2,
};

use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, ACCENT_BG_DARK, DANGER, MUTED, TEXT, overlay};

const ROW_HEIGHT: f32 = 24.0;
/// Hueco entre un botón de la barra y su menú, para que empiece por debajo de ella.
const MENU_GAP: f32 = 3.0;

/// Botón de la barra («Archivo», «Terminal») que abre un menú flotante con el aspecto de la app anterior:
/// panel oscuro, filas planas de 12 px y el atajo en gris a la derecha.
pub fn dropdown(ui: &mut Ui, label: &str, width: f32, add_items: impl FnOnce(&mut Ui)) {
    // Chip de la barra: texto 12 px gris; al pasar (o con el menú abierto), fondo de acento oscuro y texto claro.
    // Se recuerda si estaba abierto: el botón se dibuja antes de saberlo.
    let memory = Id::unique(("menu-open", label));
    let was_open = ui.data(|d| d.get_temp::<bool>(memory)).unwrap_or(false);
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        for state in [&mut v.widgets.hovered, &mut v.widgets.active] {
            state.weak_bg_fill = ACCENT_BG_DARK.get();
            state.fg_stroke = Stroke::new(1.0, TEXT.get());
            state.corner_radius = CornerRadius::same(5);
        }
        if was_open {
            v.widgets.inactive = v.widgets.hovered;
        }
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(12.0));
        let response = ui.button(label);

        let shown = egui::Popup::menu(&response)
            .gap(MENU_GAP)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .info(egui::UiStackInfo::new(UiKind::Menu))
            .show(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                add_items(ui);
            });
        let open = shown.is_some();
        if open != was_open {
            ui.data_mut(|d| d.insert_temp(memory, open));
            ui.ctx().request_repaint();
        }
    });
}

/// Una fila del menú: texto a la izquierda y, si lo hay, el atajo a la derecha.
pub fn item(ui: &mut Ui, label: &str, shortcut: Option<&str>, enabled: bool) -> Response {
    row(ui, None, label, shortcut, enabled, TEXT.get())
}

/// Si la fila está resaltada. Hay un solo resalte para el ratón y el teclado: al mover el ratón
/// sobre una fila se le da el foco, y desde ahí siguen las flechas (que mueve egui).
fn highlighted(ui: &Ui, response: &Response) -> bool {
    if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
        response.request_focus();
    }
    response.hovered() || response.has_focus()
}

/// Fila que despliega otra lista a un lado.
pub fn submenu(ui: &mut Ui, label: &str, width: f32, add_items: impl FnOnce(&mut Ui)) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let hot = highlighted(ui, &response);
    // El hueco del resalte va antes que el texto; se rellena al saber si el submenú está abierto.
    let background = ui.painter().add(egui::Shape::Noop);
    let painter = ui.painter();
    painter.text(
        rect.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        TEXT.get(),
    );
    chevron(
        painter,
        rect.right_center() - vec2(12.0, 0.0),
        false,
        MUTED.get(),
    );
    let open = egui::containers::menu::SubMenu::new().show(ui, &response, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        add_items(ui);
    });
    // Con el teclado o el ratón dentro del submenú, su fila sigue marcada.
    if hot || open.is_some() {
        let fill = egui::epaint::RectShape::filled(rect, 3.0, ACCENT.get().gamma_multiply(0.3));
        ui.painter().set(background, fill);
    }
}

/// Fila con su icono delante.
pub fn icon_item(ui: &mut Ui, icon: ImageSource<'_>, label: &str) -> Response {
    row(ui, Some(icon), label, None, true, TEXT.get())
}

/// Fila de algo que borra: en rojo, icono incluido.
pub fn danger_item(ui: &mut Ui, icon: ImageSource<'_>, label: &str) -> Response {
    row(ui, Some(icon), label, None, true, DANGER.get())
}

fn row(
    ui: &mut Ui,
    icon: Option<ImageSource<'_>>,
    label: &str,
    shortcut: Option<&str>,
    enabled: bool,
    color: Color32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW_HEIGHT),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hot = enabled && highlighted(ui, &response);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if hot {
            painter.rect_filled(rect, 3.0, ACCENT.get().gamma_multiply(0.3));
        }
        let text = if enabled {
            color
        } else {
            MUTED.get().gamma_multiply(0.6)
        };
        // El icono (14 px en una caja de 16) y, a 8 px, el texto.
        let indent = if icon.is_some() { 36.0 } else { 12.0 };
        if let Some(source) = icon {
            let center = rect.left_center() + vec2(20.0, 0.0);
            let tint = if color == DANGER.get() {
                DANGER.get()
            } else {
                MUTED.get()
            };
            egui::Image::new(source)
                .tint(tint)
                .paint_at(ui, Rect::from_center_size(center, vec2(14.0, 14.0)));
        }
        painter.text(
            rect.left_center() + vec2(indent, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            text,
        );
        if let Some(shortcut) = shortcut {
            painter.text(
                rect.right_center() - vec2(12.0, 0.0),
                Align2::RIGHT_CENTER,
                shortcut,
                FontId::proportional(11.0),
                MUTED.get().gamma_multiply(if enabled { 1.0 } else { 0.6 }),
            );
        }
    }
    if response.clicked() {
        // Si se eligió con el teclado, esa tecla se gasta aquí: lo que la fila abra (un diálogo,
        // la búsqueda) la tomaría como su respuesta.
        ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            i.consume_key(egui::Modifiers::NONE, egui::Key::Space);
        });
        ui.close_kind(UiKind::Menu);
    }
    response
}

/// Línea fina entre grupos de filas (`mx-2 my-1 border-t border-ov/8`).
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(
        rect.x_range().shrink(8.0),
        rect.center().y,
        Stroke::new(1.0, overlay(20)),
    );
}

#[cfg(test)]
mod tests {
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
}
