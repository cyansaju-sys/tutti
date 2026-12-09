use super::*;
use std::path::PathBuf;

fn agent(command: &str) -> Agent {
    Agent {
        name: command.to_owned(),
        command: command.to_owned(),
        path: PathBuf::from(command),
        args: Vec::new(),
        custom: false,
    }
}

#[test]
fn the_chosen_agent_wins_while_it_is_installed() {
    let mut picker = Picker::default();
    picker.set_list(vec![agent("codex"), agent("claude")]);
    assert_eq!(picker.current().unwrap().command, "claude");
    picker.chosen = Some("codex".to_owned());
    assert_eq!(picker.current().unwrap().command, "codex");
    picker.set_list(vec![agent("claude")]);
    assert_eq!(picker.current().unwrap().command, "claude");
}

#[test]
fn choosing_inside_a_dialog_keeps_the_dialog_open() {
    use eframe::egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Shape};

    let ctx = Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut picker = Picker::default();
    picker.set_list(vec![agent("claude"), agent("codex")]);
    let mut closed = false;
    // Dibuja un fotograma; devuelve dónde quedó pintado cada texto.
    let mut run = |picker: &mut Picker, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            closed |= crate::ui::dialog::show(ui.ctx(), "test", 400.0, None, |ui| {
                picker.show(ui);
            });
        });
        output.textures_delta.clear();
        let texts: Vec<(String, Pos2)> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    t.visual_bounding_rect().center(),
                )),
                _ => None,
            })
            .collect();
        texts
    };
    let mut click = |picker: &mut Picker, label: &str| {
        let mut texts = Vec::new();
        for _ in 0..3 {
            texts = run(picker, Vec::new());
        }
        let at = texts.iter().rfind(|t| t.0 == label).unwrap().1;
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(picker, vec![Event::PointerMoved(at)]);
        run(picker, vec![button(true)]);
        run(picker, vec![button(false)]);
        run(picker, Vec::new());
    };
    click(&mut picker, "claude");
    click(&mut picker, "codex");
    assert_eq!(picker.current().unwrap().command, "codex");
    assert!(!closed);
}
