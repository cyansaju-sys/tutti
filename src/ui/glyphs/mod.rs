//! Iconos pequeños dibujados con trazos (flechas y botones de acciones), compartidos por los widgets.

use eframe::egui::{self, Pos2, Stroke, pos2, vec2};

/// Tamaño de los iconos de texto: el de las filas del explorador.
const ICON: f32 = 14.0;

/// Flechita de carpeta (▸ cerrada, ▾ abierta), dibujada con trazos.
pub fn chevron(painter: &egui::Painter, c: Pos2, open: bool, color: egui::Color32) {
    let stroke = Stroke::new(1.4, color);
    let (a, b, d) = if open {
        (
            pos2(c.x - 4.0, c.y - 2.0),
            pos2(c.x, c.y + 2.0),
            pos2(c.x + 4.0, c.y - 2.0),
        )
    } else {
        (
            pos2(c.x - 2.0, c.y - 4.0),
            pos2(c.x + 2.0, c.y),
            pos2(c.x - 2.0, c.y + 4.0),
        )
    };
    painter.line_segment([a, b], stroke);
    painter.line_segment([b, d], stroke);
}

/// Agrandar (esquinas hacia fuera) o devolver al tamaño de antes (esquinas hacia dentro).
pub fn expand(painter: &egui::Painter, c: Pos2, restore: bool, color: egui::Color32) {
    let stroke = Stroke::new(1.3, color);
    // Distancia del centro a cada esquina y largo de cada brazo.
    let (reach, arm) = if restore { (2.0, 3.0) } else { (5.0, 3.5) };
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = pos2(c.x + sx * reach, c.y + sy * reach);
        // Hacia fuera los brazos entran hacia el centro; hacia dentro, salen de él.
        let out = if restore { 1.0 } else { -1.0 };
        painter.line_segment([corner, pos2(corner.x + sx * arm * out, corner.y)], stroke);
        painter.line_segment([corner, pos2(corner.x, corner.y + sy * arm * out)], stroke);
    }
}

/// Los iconos de los botones se dibujaron para 16 px; se escalan al tamaño de los de las filas.
const ICON_SCALE: f32 = ICON / 16.0;

fn sc(x: f32, y: f32) -> egui::Vec2 {
    vec2(x * ICON_SCALE, y * ICON_SCALE)
}

fn s(color: egui::Color32) -> Stroke {
    Stroke::new(1.3, color)
}

fn plus(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    p.line_segment([c + sc(-2.5, 0.0), c + sc(2.5, 0.0)], s(color));
    p.line_segment([c + sc(0.0, -2.5), c + sc(0.0, 2.5)], s(color));
}

pub fn icon_new_file(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let pts = vec![
        c + sc(-4.5, -6.0),
        c + sc(1.5, -6.0),
        c + sc(5.0, -2.5),
        c + sc(5.0, 6.0),
        c + sc(-4.5, 6.0),
    ];
    p.add(egui::Shape::closed_line(pts, s(color)));
    plus(p, c + sc(0.0, 1.5), color);
}

pub fn icon_new_folder(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let pts = vec![
        c + sc(-6.5, -4.5),
        c + sc(-2.5, -4.5),
        c + sc(-1.0, -2.5),
        c + sc(6.5, -2.5),
        c + sc(6.5, 5.0),
        c + sc(-6.5, 5.0),
    ];
    p.add(egui::Shape::closed_line(pts, s(color)));
    plus(p, c + sc(0.0, 1.5), color);
}

pub fn icon_refresh(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let r = 5.5 * ICON_SCALE;
    let pts: Vec<Pos2> = (0..=18)
        .map(|i| {
            let a = -0.4 + std::f32::consts::TAU * 0.82 * (i as f32 / 18.0);
            c + sc(r * a.cos(), r * a.sin())
        })
        .collect();
    let end = *pts.last().unwrap();
    p.add(egui::Shape::line(pts, s(color)));
    p.line_segment([end, end + sc(-3.0, -0.5)], s(color));
    p.line_segment([end, end + sc(0.5, -3.2)], s(color));
}

pub fn icon_collapse(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    // Dos flechas que se juntan hacia el centro.
    p.line_segment([c + sc(-4.0, -5.0), c + sc(0.0, -1.5)], s(color));
    p.line_segment([c + sc(0.0, -1.5), c + sc(4.0, -5.0)], s(color));
    p.line_segment([c + sc(-4.0, 5.0), c + sc(0.0, 1.5)], s(color));
    p.line_segment([c + sc(0.0, 1.5), c + sc(4.0, 5.0)], s(color));
}

pub fn icon_open_folder(p: &egui::Painter, c: Pos2, color: egui::Color32) {
    let back = vec![
        c + sc(-6.5, 4.5),
        c + sc(-6.5, -4.5),
        c + sc(-2.5, -4.5),
        c + sc(-1.0, -2.5),
        c + sc(4.5, -2.5),
        c + sc(4.5, -0.5),
    ];
    p.add(egui::Shape::line(back, s(color)));
    let front = vec![
        c + sc(-6.5, 4.5),
        c + sc(-4.0, -0.5),
        c + sc(7.0, -0.5),
        c + sc(4.5, 4.5),
    ];
    p.add(egui::Shape::closed_line(front, s(color)));
}

/// Tres puntos que se encienden por turnos: algo está trabajando. Caben en un icono de 12 px.
pub fn typing_dots(ui: &egui::Ui, center: Pos2, color: egui::Color32) {
    let time = ui.input(|i| i.time) as f32;
    for n in 0..3 {
        // Cada punto va un tercio de vuelta por detrás del anterior.
        let phase = (time * 1.2 - n as f32 / 3.0).rem_euclid(1.0);
        let lit = (phase * std::f32::consts::PI).sin().powi(2);
        ui.painter().circle_filled(
            center + egui::vec2((n - 1) as f32 * 4.5, 0.0),
            1.6,
            color.gamma_multiply(0.3 + 0.7 * lit),
        );
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(50));
}
