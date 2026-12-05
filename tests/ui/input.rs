use super::*;
use eframe::egui;

#[test]
fn the_field_keeps_its_padding() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    let mut height = 0.0;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        height = ui.add(single(&mut text, "Nombre")).rect.height();
    });
    output.textures_delta.clear();
    assert!((30.0..=36.0).contains(&height), "alto: {height}");
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        height = ui.add(slim(&mut text, "Buscar")).rect.height();
    });
    output.textures_delta.clear();
    assert!((18.0..=24.0).contains(&height), "alto: {height}");
}
