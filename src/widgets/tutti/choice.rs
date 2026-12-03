//! Diálogo «¿Cómo quieres crear…?»: un formulario guiado o pedírselo a un agente.

use eframe::egui::{self, Context, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::functions::tutti::Section;
use crate::ui::dialog;
use crate::ui::glyphs::chevron;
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
    let closed = dialog::show(ctx, "tutti-choice", 460.0, Some(t.title), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        if option(ui, Icon::Form, t.form, t.form_hint, true) {
            pick = Some(Pick::Form);
        }
        // Sin agentes integrados todavía, esta opción se ve apagada (como en la app anterior sin agente instalado).
        option(
            ui,
            Icon::Agent,
            "Pedírselo al agente",
            super::parts::NO_AGENT,
            false,
        );
    });
    pick.or(closed.then_some(Pick::Close))
}

enum Icon {
    Form,
    Agent,
}

/// Una opción del diálogo: icono, título, explicación y flecha. Devuelve si se pulsó (solo si está activa).
fn option(ui: &mut Ui, icon: Icon, title: &str, hint: &str, enabled: bool) -> bool {
    let width = ui.available_width();
    let text_x = 14.0 + 32.0 + 12.0;
    let hint_galley = ui.painter().layout(
        hint.to_owned(),
        FontId::proportional(11.0),
        MUTED.get(),
        width - text_x - 34.0,
    );
    let height = (24.0 + 13.0 + 2.0 + hint_galley.size().y).max(58.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 8.0, ACCENT_BG.get());
    }
    let border = if hovered { ACCENT.get() } else { LINE.get() };
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let dim = |c: egui::Color32| if enabled { c } else { c.gamma_multiply(0.45) };
    let boxr = Rect::from_center_size(
        pos2(rect.left() + 14.0 + 16.0, rect.center().y),
        vec2(32.0, 32.0),
    );
    ui.painter().rect_filled(boxr, 6.0, overlay(15));
    glyph(ui, boxr.center(), icon, dim(ACCENT.get()));
    let title_g = ui.painter().layout_no_wrap(
        title.to_owned(),
        FontId::proportional(13.0),
        dim(TEXT.get()),
    );
    let top = rect.center().y - (title_g.size().y + 2.0 + hint_galley.size().y) / 2.0;
    let tx = rect.left() + text_x;
    ui.painter()
        .galley(pos2(tx, top), title_g.clone(), dim(TEXT.get()));
    ui.painter()
        .galley(pos2(tx + 0.5, top), title_g.clone(), dim(TEXT.get()));
    ui.painter().galley(
        pos2(tx, top + title_g.size().y + 2.0),
        hint_galley,
        dim(MUTED.get()),
    );
    if enabled {
        chevron(
            ui.painter(),
            pos2(rect.right() - 20.0, rect.center().y),
            false,
            MUTED.get(),
        );
    }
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
