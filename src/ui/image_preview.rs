//! La vista grande de una imagen adjunta: se abre al pulsar su ficha y se cierra con la ×, con Esc o
//! pulsando fuera.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Context, Id, Response, Sense, vec2};

use crate::ui::dialog;

/// La imagen que se está viendo y su tamaño en píxeles.
type Shown = (PathBuf, (u32, u32));

fn id() -> Id {
    Id::unique("image-preview")
}

pub fn open(ctx: &Context, path: &Path) {
    // Solo se lee la cabecera; si no se puede, no hay nada que enseñar.
    if let Ok(size) = image::image_dimensions(path) {
        ctx.data_mut(|d| d.insert_temp::<Shown>(id(), (path.to_owned(), size)));
    }
}

/// Lo que hace que una parte de la ficha abra la imagen al pulsarla.
pub fn on_click(part: Response, path: &Path) {
    let part = part
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if part.clicked() {
        open(&part.ctx, path);
    }
}

/// El tamaño al que se ve: entera dentro de `room`, sin agrandarla.
fn fitted((width, height): (u32, u32), room: egui::Vec2) -> egui::Vec2 {
    let size = vec2(width as f32, height as f32);
    size * (room.x / size.x).min(room.y / size.y).min(1.0)
}

pub fn show(ctx: &Context) {
    let Some((path, size)) = ctx.data(|d| d.get_temp::<Shown>(id())) else {
        return;
    };
    let size = fitted(size, ctx.content_rect().size() * vec2(0.85, 0.75));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Los 36 px son los márgenes del diálogo; el mínimo deja sitio al nombre.
    let width = size.x.max(280.0) + 36.0;
    let closed = dialog::show(ctx, "image-preview", width, Some(&name), |ui| {
        ui.vertical_centered(|ui| {
            let image = egui::Image::new(format!("file://{}", path.display()));
            ui.add(image.fit_to_exact_size(size).corner_radius(8.0));
        });
    });
    if closed {
        ctx.data_mut(|d| d.remove::<Shown>(id()));
    }
}

#[cfg(test)]
#[path = "../../tests/ui/image_preview.rs"]
mod tests;
