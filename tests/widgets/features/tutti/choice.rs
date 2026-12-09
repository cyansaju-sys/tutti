use super::*;
use crate::functions::ai::agents::Agent;
use eframe::egui::{Pos2, RawInput};

fn picker() -> Picker {
    let mut picker = Picker::default();
    picker.set_list(vec![Agent {
        name: "Claude Code".to_owned(),
        command: "claude".to_owned(),
        path: "claude".into(),
        args: Vec::new(),
        custom: false,
    }]);
    picker
}

/// Alto de la tarjeta del diálogo una vez asentada.
fn height(id: &str, add: impl Fn(&Context)) -> f32 {
    let ctx = Context::default();
    egui_extras::install_image_loaders(&ctx);
    for _ in 0..4 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| add(ui.ctx()));
        output.textures_delta.clear();
    }
    ctx.memory(|m| m.area_rect(eframe::egui::Id::unique(id)))
        .map_or(0.0, |r| r.height())
}

#[test]
fn the_dialogs_are_only_as_tall_as_their_content() {
    let spec = height("tutti-spec", |ctx| {
        spec(ctx, &mut String::new(), None, true, &mut picker());
    });
    let choose = height("tutti-choice", |ctx| {
        show(ctx, &mut Choice::default(), &mut picker());
    });
    let describe = height("tutti-choice", |ctx| {
        let mut state = Choice {
            describing: true,
            idea: String::new(),
        };
        show(ctx, &mut state, &mut picker());
    });
    for (name, h) in [("spec", spec), ("choose", choose), ("describe", describe)] {
        println!("{name}: {h}");
        assert!((100.0..320.0).contains(&h), "{name}: {h}");
    }
}
