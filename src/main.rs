// Sin consola detrás de la ventana en Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod functions;
mod i18n;
mod ui;
mod widgets;

use eframe::egui;

/// El logo, pasado de SVG a píxeles.
fn window_icon() -> egui::IconData {
    let svg = include_bytes!("../assets/logo.svg");
    let size = egui::SizeHint::Width(256);
    egui_extras::image::load_svg_bytes_with_size(svg, size, &Default::default())
        .map(|image| egui::IconData {
            rgba: image.as_raw().to_vec(),
            width: image.width() as u32,
            height: image.height() as u32,
        })
        .unwrap_or_default()
}

fn main() -> eframe::Result {
    // Antigravity lanza la app así: solo hace de puente con el reparto de tareas, sin ventana.
    if std::env::args().any(|a| a == functions::orchestra::launch::BRIDGE_ARG) {
        functions::orchestra::bridge::run();
        return Ok(());
    }
    // Lo usa el comando `tutti` de la terminal.
    if std::env::args().any(|a| a == "--tutti-version") {
        println!("{}", functions::system::changelog::VERSION);
        return Ok(());
    }
    // El logo de la ventana en X11 y Windows. Wayland no lo admite: busca el `.desktop` que se llame
    // como el identificador de la aplicación (`tutti.desktop`) y usa el suyo.
    let icon = window_icon();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tutti")
            .with_app_id("tutti")
            .with_icon(icon)
            .with_decorations(false)
            // Transparente para que se vean las esquinas redondeadas.
            .with_transparent(true)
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
            i18n::init();
            Ok(Box::new(app::App::new(&cc.egui_ctx)))
        }),
    )
}
