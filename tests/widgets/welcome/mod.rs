use super::*;
use eframe::egui::{Pos2, RawInput};

#[test]
fn it_draws_in_narrow_and_wide_areas_without_asking_for_anything() {
    for width in [240.0, 1200.0] {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut welcome = Welcome {
            recent: (0..8)
                .map(|i| PathBuf::from(format!("/tmp/p{i}")))
                .collect(),
            loaded: Some(Instant::now()),
            ..Default::default()
        };
        for _ in 0..2 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 500.0))),
                ..Default::default()
            };
            let mut event = None;
            let mut output = ctx.run_ui(input, |ui| event = welcome.show(ui, None));
            output.textures_delta.clear();
            assert!(event.is_none());
        }
        assert!(welcome.height > 0.0);
    }
}
