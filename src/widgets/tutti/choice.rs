//! Diálogo «¿Cómo quieres crear…?»: un formulario guiado o pedírselo a un agente.

use eframe::egui::{
    self, Align2, Context, FontId, Id, Margin, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};

use crate::functions::tutti::Section;
use crate::ui::dialog;
use crate::ui::theme::{ACCENT, ACCENT_BG, LINE, MUTED, TEXT, overlay};

pub enum Pick {
    Form,
    Close,
}

struct Texts {
    title: &'static str,
    form: &'static str,
    form_hint: &'static str,
}

fn texts(s: Section) -> Texts {
    match s {
        Section::Hooks => Texts {
            title: "¿Cómo quieres crear el hook?",
            form: "Crear un hook",
            form_hint: "Un formulario guiado: eliges el evento y qué hace, un comando o pedirle algo al agente.",
        },
        Section::Steering => Texts {
            title: "¿Cómo quieres crear el steering?",
            form: "Crear un steering",
            form_hint: "Un formulario guiado: le pones nombre y eliges cuándo se entrega al agente.",
        },
        _ => Texts {
            title: "¿Cómo quieres crear la skill?",
            form: "Crear una skill",
            form_hint: "Un formulario guiado: le pones nombre y dices cuándo usarla.",
        },
    }
}

/// Muestra el diálogo; devuelve lo que se eligió, si se eligió algo.
pub fn show(ctx: &Context, section: Section) -> Option<Pick> {
    let t = texts(section);
    let mut pick = None;
    let (crossed, dismissed) = dialog::frame(ctx, "tutti-choice", 360.0, Margin::same(6), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let crossed = header(ui, t.title);
        if option(ui, Icon::Form, t.form, t.form_hint, true) {
            pick = Some(Pick::Form);
        }
        // Sin agentes integrados todavía, esta opción se ve apagada (como en la app anterior
        // sin agente instalado).
        option(
            ui,
            Icon::Agent,
            "Pedírselo al agente",
            super::parts::NO_AGENT,
            false,
        );
        crossed
    });
    pick.or((crossed || dismissed).then_some(Pick::Close))
}

/// Título pequeño y × en una sola línea; devuelve si se pulsó la ×.
fn header(ui: &mut Ui, title: &str) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    ui.painter().text(
        pos2(row.left() + 8.0, row.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(11.5),
        MUTED.get(),
    );
    let r = Rect::from_center_size(pos2(row.right() - 11.0, row.center().y), vec2(20.0, 20.0));
    let response = ui.interact(r, Id::unique("tutti-choice-close"), Sense::click());
    let color = if response.hovered() {
        ui.painter().rect_filled(r, 5.0, overlay(15));
        TEXT.get()
    } else {
        MUTED.get()
    };
    for d in [vec2(3.5, 3.5), vec2(3.5, -3.5)] {
        ui.painter()
            .line_segment([r.center() - d, r.center() + d], Stroke::new(1.2, color));
    }
    response.clicked()
}

enum Icon {
    Form,
    Agent,
}

/// Una opción en forma de fila: icono, título y explicación. Devuelve si se pulsó (solo si está
/// activa).
fn option(ui: &mut Ui, icon: Icon, title: &str, hint: &str, enabled: bool) -> bool {
    let width = ui.available_width();
    let text_x = 36.0;
    let hint_galley = ui.painter().layout(
        hint.to_owned(),
        FontId::proportional(11.0),
        MUTED.get(),
        width - text_x - 8.0,
    );
    let title_g =
        ui.painter()
            .layout_no_wrap(title.to_owned(), FontId::proportional(12.5), TEXT.get());
    let text_height = title_g.size().y + 1.0 + hint_galley.size().y;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, text_height + 12.0), sense);
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
    }
    let border = if hovered { ACCENT.get() } else { LINE.get() };
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let dim = |c: egui::Color32| if enabled { c } else { c.gamma_multiply(0.45) };
    let top = rect.center().y - text_height / 2.0;
    glyph(
        ui,
        pos2(rect.left() + 18.0, top + title_g.size().y / 2.0 + 1.0),
        icon,
        dim(ACCENT.get()),
    );
    let tx = rect.left() + text_x;
    let below = top + title_g.size().y + 1.0;
    ui.painter()
        .galley_with_override_text_color(pos2(tx, top), title_g, dim(TEXT.get()));
    ui.painter()
        .galley_with_override_text_color(pos2(tx, below), hint_galley, dim(MUTED.get()));
    enabled && resp.clicked()
}

/// Iconos pequeños dibujados con trazos: un formulario con lápiz y un robot.
fn glyph(ui: &Ui, c: Pos2, icon: Icon, color: egui::Color32) {
    let p = ui.painter();
    let s = Stroke::new(1.4, color);
    match icon {
        Icon::Form => {
            for (i, w) in [8.0, 8.0, 5.0].iter().enumerate() {
                let y = c.y - 5.0 + i as f32 * 4.5;
                p.line_segment([pos2(c.x - 7.0, y), pos2(c.x - 7.0 + w, y)], s);
            }
            p.line_segment([pos2(c.x + 1.0, c.y + 6.0), pos2(c.x + 7.0, c.y)], s);
            p.line_segment([pos2(c.x + 1.0, c.y + 6.0), pos2(c.x + 0.5, c.y + 7.5)], s);
        }
        Icon::Agent => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(0.0, 1.5), vec2(14.0, 10.0)),
                3.0,
                s,
                egui::StrokeKind::Middle,
            );
            p.line_segment([pos2(c.x, c.y - 3.5), pos2(c.x, c.y - 6.5)], s);
            p.circle_filled(pos2(c.x - 3.0, c.y + 1.0), 1.4, color);
            p.circle_filled(pos2(c.x + 3.0, c.y + 1.0), 1.4, color);
        }
    }
}
