mod app;
mod functions;
mod ui;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tutti")
            .with_decorations(false)
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Tutti",
        options,
        Box::new(|cc| {
            ui::theme::apply(&cc.egui_ctx);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            #[cfg(feature = "hot")]
            {
                // Al aplicarse un parche se redibuja la ventana al momento.
                let ctx = cc.egui_ctx.clone();
                dioxus_devtools::connect_subsecond();
                dioxus_devtools::subsecond::register_handler(std::sync::Arc::new(move || {
                    ctx.request_repaint();
                }));
            }
            Ok(Box::new(app::App::default()))
        }),
    )
}
