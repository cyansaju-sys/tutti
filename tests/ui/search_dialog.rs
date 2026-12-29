use super::*;

#[test]
fn arrows_wrap_around_the_list() {
    let keys = |down, up| Keys {
        down,
        up,
        enter: false,
    };
    assert_eq!(keys(true, false).step(2, 3), 0);
    assert_eq!(keys(false, true).step(0, 3), 2);
    assert_eq!(keys(false, false).step(1, 3), 1);
    assert_eq!(keys(true, false).step(0, 0), 0);
}

/// El hueco sobre el buscador (desde el borde de dentro de la tarjeta), con y sin papelera.
fn gap_above_field(action: Option<&str>) -> f32 {
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut gap = 0.0;
    // Dos fotogramas: en el primero la ventana aún se está midiendo.
    for _ in 0..2 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut query = String::new();
            show_with_action(ui.ctx(), "gap", "", &mut query, action, |ui, _, field| {
                gap = field.rect.top() - ui.max_rect().top();
                if action.is_some() {
                    // La papelera (6 px de hueco y 24 de lado) cabe a la derecha.
                    assert!(field.rect.right() + 30.0 <= ui.max_rect().right() + 0.5);
                }
            });
        });
        out.textures_delta.clear();
    }
    gap
}

#[test]
fn the_trash_button_adds_no_space_above_the_field() {
    let plain = gap_above_field(None);
    let with_button = gap_above_field(Some("Limpiar"));
    assert_eq!(with_button, plain);
}
