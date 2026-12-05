use super::*;

/// Alto del contenido tras varios fotogramas con ese texto buscado.
fn height(ctx: &egui::Context, picker: &mut Picker, query: &str) -> f32 {
    picker.query = query.into();
    let mut height = 0.0;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut query = picker.query.clone();
            search_dialog::show(ui.ctx(), "git-picker", "", &mut query, |ui, _, field| {
                picker.content(ui, field);
                height = ui.min_rect().height();
            });
        });
        output.textures_delta.clear();
    }
    height
}

#[test]
fn the_list_grows_again_after_clearing_the_search() {
    let branch = |i: usize| Branch {
        name: format!("rama-{i}"),
        current: i == 0,
        remote: false,
        time: 0,
        author: "a".into(),
        hash: "abc".into(),
        subject: "s".into(),
    };
    let mut picker = Picker {
        view: View::Branches,
        query: String::new(),
        branches: (0..6).map(branch).collect(),
        worktrees: Vec::new(),
        focus: true,
        removing: None,
        agents: Vec::new(),
    };
    let ctx = egui::Context::default();
    let full = height(&ctx, &mut picker, "");
    assert!(height(&ctx, &mut picker, "nada-coincide") < full);
    let again = height(&ctx, &mut picker, "");
    assert!((again - full).abs() < 1.0, "antes {full}, después {again}");
}
