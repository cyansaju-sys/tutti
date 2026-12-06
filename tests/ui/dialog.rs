use super::*;

/// Un fotograma con las teclas dadas; devuelve lo que contestó el diálogo.
fn frame_with(ctx: &egui::Context, question: &mut Confirm, keys: &[egui::Key]) -> Option<Answer> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
        events: keys
            .iter()
            .map(|&key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .collect(),
        ..Default::default()
    };
    let mut answer = None;
    let mut output = ctx.run_ui(input, |ui| answer = question.show(ui.ctx()));
    // Sin pantalla no hay quien suba las texturas.
    output.textures_delta.clear();
    answer
}

fn answer_to(key: egui::Key) -> Option<Answer> {
    let ctx = egui::Context::default();
    let mut question = Confirm::new("¿Borrar?", "Borrar").danger();
    for _ in 0..3 {
        assert_eq!(frame_with(&ctx, &mut question, &[]), None);
    }
    frame_with(&ctx, &mut question, &[key])
}

#[test]
fn enter_and_escape_cancel_by_default() {
    assert_eq!(answer_to(egui::Key::Enter), Some(Answer::Cancel));
    assert_eq!(answer_to(egui::Key::Escape), Some(Answer::Cancel));
}
