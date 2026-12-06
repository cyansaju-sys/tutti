use super::*;
use eframe::egui::{Context, RawInput};

#[test]
fn notices_do_not_overlap() {
    let notices: Vec<Notice> = ["largo ".repeat(40), "corto".into()]
        .into_iter()
        .map(|text| Notice { error: false, text })
        .collect();
    let ctx = Context::default();
    let mut rows = Vec::new();
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(WIDTH);
        rows = notices
            .iter()
            .map(|notice| {
                let top = ui.cursor().top();
                item(ui, notice);
                (top, ui.cursor().top())
            })
            .collect();
    });
    output.textures_delta.clear();
    let [(top, bottom), (next, _)] = rows[..] else {
        panic!("{rows:?}")
    };
    assert!(
        bottom - top > 45.0,
        "el texto largo ocupa varias líneas: {rows:?}"
    );
    assert!(next >= bottom, "{rows:?}");
}
