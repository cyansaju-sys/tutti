//! Piezas que comparten las secciones: filas, píldoras, botones de icono, interruptor y botón discontinuo.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, FontId, Galley, Image, ImageSource, Pos2, Rect, Response, Sense, Shape,
    Stroke, Ui, pos2, text::LayoutJob, vec2,
};

use crate::ui::theme::{ACCENT, ACCENT_BG, BG, LINE, MUTED, TEXT, overlay};

pub const ROW: f32 = 28.0;
/// Lo que se explica en lo que necesita un agente, que esta versión aún no integra.
pub const NO_AGENT: &str = "Los agentes aún no están integrados en esta versión";

macro_rules! icon {
    ($name:literal) => {
        eframe::egui::include_image!(concat!("../../../assets/menu/", $name, ".svg"))
    };
}
pub(super) use icon;

pub fn paint_icon(ui: &Ui, source: ImageSource<'_>, center: Pos2, size: f32, color: Color32) {
    Image::new(source)
        .tint(color)
        .paint_at(ui, Rect::from_center_size(center, vec2(size, size)));
}

/// Texto de una sola línea, recortado con «…» si no cabe.
pub fn elided(ui: &Ui, text: &str, size: f32, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), color);
    job.wrap.max_width = width.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

/// Pinta el texto centrado en vertical desde `x`; devuelve su ancho. Con `bold`, falso negrita.
pub fn label(ui: &Ui, x: f32, cy: f32, galley: Arc<Galley>, bold: bool) -> f32 {
    let size = galley.size();
    let at = pos2(x, cy - size.y / 2.0);
    ui.painter().galley(at, galley.clone(), TEXT.get());
    if bold {
        ui.painter().galley(at + vec2(0.4, 0.0), galley, TEXT.get());
    }
    size.x
}

/// Una fila a todo lo ancho que se resalta al pasar el ratón (también sobre sus botones).
pub fn row(ui: &mut Ui, height: f32) -> (Rect, Response, bool) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter().rect_filled(rect, 4.0, ACCENT_BG.get());
    }
    (rect, response, hovered)
}

/// Píldora pegada a `right`; devuelve su borde izquierdo.
pub fn pill(ui: &Ui, right: f32, cy: f32, text: &str, fg: Color32, bg: Color32) -> f32 {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(9.0), fg);
    let rect = Rect::from_min_max(
        pos2(right - g.size().x - 12.0, cy - 7.5),
        pos2(right, cy + 7.5),
    );
    ui.painter().rect_filled(rect, 4.0, bg);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
    rect.left()
}

/// Botón cuadrado con un icono. Apagado se ve atenuado y solo explica por qué.
pub fn icon_button(
    ui: &mut Ui,
    center: Pos2,
    id: impl std::hash::Hash + std::fmt::Debug,
    source: ImageSource<'_>,
    tip: &str,
    enabled: bool,
) -> Response {
    let rect = Rect::from_center_size(center, vec2(20.0, 20.0));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(id), sense);
    let color = if !enabled {
        MUTED.get().gamma_multiply(0.35)
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, overlay(20));
        ACCENT.get()
    } else {
        MUTED.get()
    };
    paint_icon(ui, source, rect.center(), 14.0, color);
    response.on_hover_text(tip)
}

/// Interruptor: pista redondeada y bola.
pub fn switch(
    ui: &mut Ui,
    center: Pos2,
    id: impl std::hash::Hash + std::fmt::Debug,
    on: bool,
    tip: &str,
) -> bool {
    let rect = Rect::from_center_size(center, vec2(28.0, 16.0));
    let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, tip.to_owned()));
    ui.painter()
        .rect_filled(rect, 8.0, if on { ACCENT.get() } else { overlay(38) });
    let x = if on {
        rect.right() - 8.0
    } else {
        rect.left() + 8.0
    };
    ui.painter()
        .circle_filled(pos2(x, center.y), 6.0, Color32::WHITE);
    response.on_hover_text(tip).clicked()
}

/// Botón a todo lo ancho de borde discontinuo (donde todavía no hay nada).
pub fn dashed_button(ui: &mut Ui, text: &str, plus: bool, enabled: bool, tip: &str) -> bool {
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let rect = slot.shrink2(vec2(4.0, 2.0));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(("tutti-dashed", text)), sense);
    let hovered = enabled && response.hovered();
    let (border, mut fg) = if hovered {
        (ACCENT.get(), ACCENT.get())
    } else {
        (LINE.get(), MUTED.get())
    };
    if !enabled {
        fg = fg.gamma_multiply(0.5);
    }
    if hovered {
        ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
    }
    let points = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    ui.painter().extend(Shape::dashed_line(
        &points,
        Stroke::new(1.0, border),
        4.0,
        3.0,
    ));
    let g = elided(ui, text, 12.0, fg, rect.width() - 30.0);
    let lead = if plus { 20.0 } else { 0.0 };
    let x = rect.center().x - (g.size().x + lead) / 2.0;
    if plus {
        paint_icon(ui, icon!("add"), pos2(x + 7.0, rect.center().y), 15.0, fg);
    }
    ui.painter()
        .galley(pos2(x + lead, rect.center().y - g.size().y / 2.0), g, fg);
    if !tip.is_empty() {
        response.clone().on_hover_text(tip);
    }
    enabled && response.clicked()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Chip {
    /// Fondo de acento: la acción de la sección.
    Accent,
    /// Solo borde.
    Outline,
    /// Solo texto.
    Plain,
}

/// Lo que mide de ancho un `chip`.
pub fn chip_width(ui: &Ui, text: &str, with_icon: bool) -> f32 {
    let g = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::proportional(11.0),
        Color32::PLACEHOLDER,
    );
    g.size().x + if with_icon { 18.0 } else { 0.0 } + 20.0
}

/// Botón pequeño (11 px) de las secciones, con su icono si lo tiene.
pub fn chip(
    ui: &mut Ui,
    text: &str,
    source: Option<ImageSource<'_>>,
    kind: Chip,
    enabled: bool,
    tip: &str,
) -> bool {
    let base = match kind {
        Chip::Accent => ACCENT.get(),
        Chip::Outline => TEXT.get(),
        Chip::Plain => MUTED.get(),
    };
    let color = if enabled {
        base
    } else {
        base.gamma_multiply(0.4)
    };
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(11.0), color);
    let lead = if source.is_some() { 18.0 } else { 0.0 };
    let width = chip_width(ui, text, source.is_some());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 22.0), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    let hot = enabled && response.hovered();
    match kind {
        Chip::Accent => {
            let fill = if hot {
                ACCENT.get().gamma_multiply(0.28)
            } else {
                ACCENT_BG.get()
            };
            let fill = if enabled {
                fill
            } else {
                fill.gamma_multiply(0.5)
            };
            ui.painter().rect_filled(rect, 6.0, fill);
        }
        Chip::Outline => {
            if hot {
                ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
            }
            let border = Stroke::new(1.0, if hot { ACCENT.get() } else { LINE.get() });
            ui.painter()
                .rect_stroke(rect, 6.0, border, eframe::egui::StrokeKind::Inside);
        }
        Chip::Plain => {
            if hot {
                ui.painter().rect_filled(rect, 6.0, overlay(15));
            }
        }
    }
    let mut x = rect.left() + 10.0;
    if let Some(source) = source {
        paint_icon(ui, source, pos2(x + 6.0, rect.center().y), 13.0, color);
        x += lead;
    }
    ui.painter()
        .galley(pos2(x, rect.center().y - g.size().y / 2.0), g, color);
    if !tip.is_empty() {
        response.clone().on_hover_text(tip);
    }
    enabled && response.clicked()
}

/// Párrafo pequeño y apagado, con la sangría de la sección.
pub fn note(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .inner_margin(egui::Margin {
            left: 10,
            right: 6,
            top: 2,
            bottom: 2,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(egui::RichText::new(text).size(11.0).color(color)).wrap());
        });
}

/// Botón lleno de acento, centrado en `rect`.
pub fn filled_button(ui: &mut Ui, rect: Rect, text: &str) -> bool {
    let response = ui.interact(
        rect,
        ui.scope_id().with(("tutti-filled", text)),
        Sense::click(),
    );
    ui.painter().rect_filled(rect, 4.0, ACCENT.get());
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, overlay(35));
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        BG.get(),
    );
    response.clicked()
}
