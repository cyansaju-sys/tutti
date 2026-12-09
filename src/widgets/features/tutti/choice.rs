//! Los diálogos para pedirle algo a un agente, con la forma de la app anterior: «¿Cómo quieres
//! crear el hook?» (formulario o descripción) y «Nueva spec».

use eframe::egui::{
    self, Align, Context, FontId, ImageSource, Key, KeyboardShortcut, Layout, Modifiers, Rect,
    RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, pos2, vec2,
};

use super::parts::{icon, paint_icon};
use super::picker::Picker;
use crate::i18n::t;
use crate::ui::dialog::{self, Kind};
use crate::ui::glyphs::chevron;
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, DANGER, LINE, MUTED, TEXT, overlay};

const WIDTH: f32 = 460.0;
const SPEC_WIDTH: f32 = 520.0;
/// Lado del botón de enviar.
const SEND: f32 = 32.0;

pub enum Pick {
    Form,
    /// Lo que se quiere, para que lo cree el agente.
    Send(String),
    Close,
}

/// En qué paso está: eligiendo cómo, o describiéndoselo al agente.
#[derive(Default)]
pub struct Choice {
    describing: bool,
    idea: String,
}

/// Muestra el diálogo; devuelve lo que se eligió, si se eligió algo.
pub fn show(ctx: &Context, state: &mut Choice, picker: &mut Picker) -> Option<Pick> {
    let mut pick = None;
    let closed = dialog::show(ctx, "tutti-choice", WIDTH, Some(t("hc.title")), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        if state.describing {
            describe(ui, state, picker, &mut pick);
            return;
        }
        let form = icon!("edit");
        if option(ui, form, t("hc.form"), t("hc.formHint"), true) {
            pick = Some(Pick::Form);
        }
        let has_agent = picker.current().is_some();
        let hint = if has_agent {
            t("hc.agentHint")
        } else {
            t("sf.noAgent")
        };
        if option(ui, icon!("robot"), t("hc.agent"), hint, has_agent) {
            state.describing = true;
        }
    });
    pick.or(closed.then_some(Pick::Close))
}

/// El segundo paso: se escribe qué se quiere y se envía.
fn describe(ui: &mut Ui, state: &mut Choice, picker: &mut Picker, pick: &mut Option<Pick>) {
    ui.label(RichText::new(t("hf.nl")).size(11.0).color(MUTED.get()));
    // Antes que el campo, que si no se queda con la tecla.
    let shortcut = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
    let edit = TextEdit::multiline(&mut state.idea).desired_rows(4);
    let response = ui.add(input::styled(edit, t("hf.nlPh")));
    if ui.memory(|m| m.focused().is_none()) {
        response.request_focus();
    }
    note(ui, t("hf.nlHint"));
    ui.add_space(4.0);
    let ready = picker.current().is_some() && !state.idea.trim().is_empty();
    let (mut send, mut back) = (false, false);
    footer(
        ui,
        |ui| back = dialog::button(ui, t("hc.back"), Kind::Ghost, true).clicked(),
        |ui| {
            send = dialog::button(ui, t("hf.nlSend"), Kind::Primary, ready).clicked();
            picker.show(ui);
        },
    );
    if back {
        state.describing = false;
    }
    if (send || shortcut) && ready {
        *pick = Some(Pick::Send(state.idea.clone()));
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum SpecPick {
    Send,
    /// Crear los tres archivos vacíos.
    Empty,
    Close,
}

/// «Nueva spec»: se escribe qué se quiere y se envía con Enter o con el botón.
pub fn spec(
    ctx: &Context,
    text: &mut String,
    error: Option<&str>,
    fresh: bool,
    picker: &mut Picker,
) -> Option<SpecPick> {
    let mut pick = None;
    let closed = dialog::show(ctx, "tutti-spec", SPEC_WIDTH, Some(t("sf.title")), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        note(ui, t("sf.subtitle"));
        let written = !text.trim().is_empty();
        let ready = written && picker.current().is_some();
        ui.horizontal(|ui| {
            // El botón queda a la altura de la última línea del campo.
            ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let clicked = send_button(ui, ready);
                // Enter envía; con Mayús, otra línea.
                let newline = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
                let edit = TextEdit::multiline(text)
                    .desired_rows(1)
                    .return_key(newline);
                let response = ui.add(input::styled(edit, ""));
                let enter = response.has_focus()
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                if fresh {
                    response.request_focus();
                }
                if clicked || (enter && ready) {
                    pick = Some(SpecPick::Send);
                }
            });
        });
        if let Some(error) = error {
            ui.label(RichText::new(error).size(11.0).color(DANGER.get()));
        }
        ui.add_space(4.0);
        footer(
            ui,
            |ui| {
                if dialog::button(ui, t("sf.createEmpty"), Kind::Ghost, written).clicked() {
                    pick = Some(SpecPick::Empty);
                }
            },
            |ui| picker.show(ui),
        );
    });
    pick.or(closed.then_some(SpecPick::Close))
}

/// La última fila: una alternativa a la izquierda y, a la derecha, lo principal (se añade de
/// derecha a izquierda).
fn footer(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), 28.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        left(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            right(ui);
        });
    });
}

fn note(ui: &mut Ui, text: &str) {
    let text = RichText::new(text).size(11.0).color(MUTED.get());
    ui.add(egui::Label::new(text).wrap());
}

/// Botón cuadrado de acento con la flecha de enviar.
fn send_button(ui: &mut Ui, enabled: bool) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(SEND, SEND), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, t("sf.create")));
    let alpha = if enabled { 1.0 } else { 0.4 };
    ui.painter()
        .rect_filled(rect, 8.0, ACCENT.get().gamma_multiply(alpha));
    if enabled && (response.hovered() || response.has_focus()) {
        ui.painter().rect_filled(rect, 8.0, overlay(35));
    }
    paint_icon(ui, icon!("send"), rect.center(), 15.0, BG.get());
    response.on_hover_text(t("sf.create")).clicked() && enabled
}

/// Una opción en forma de tarjeta: icono en su recuadro, título, explicación y, si está activa, la
/// flecha. Devuelve si se pulsó.
fn option(ui: &mut Ui, source: ImageSource<'_>, title: &str, hint: &str, enabled: bool) -> bool {
    let width = ui.available_width();
    // 14 de margen, 32 del recuadro y 12 de hueco; a la derecha, la flecha.
    let text_x = 58.0;
    let hint_width = width - text_x - 40.0;
    let hint_galley = ui.painter().layout(
        hint.to_owned(),
        FontId::proportional(11.0),
        MUTED.get(),
        hint_width,
    );
    let title_galley =
        ui.painter()
            .layout_no_wrap(title.to_owned(), FontId::proportional(13.0), TEXT.get());
    let text_height = title_galley.size().y + 2.0 + hint_galley.size().y;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let height = text_height.max(32.0) + 24.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, title));
    let hot = enabled && (response.hovered() || response.has_focus());
    if hot {
        ui.painter().rect_filled(rect, 8.0, ACCENT_BG.get());
    }
    let border = if hot { ACCENT.get() } else { LINE.get() };
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, border), StrokeKind::Inside);
    let dim = |c: egui::Color32| if enabled { c } else { c.gamma_multiply(0.45) };

    let square = Rect::from_min_size(
        pos2(rect.left() + 14.0, rect.center().y - 16.0),
        vec2(32.0, 32.0),
    );
    ui.painter().rect_filled(square, 6.0, overlay(15));
    paint_icon(ui, source, square.center(), 18.0, dim(ACCENT.get()));

    let top = rect.center().y - text_height / 2.0;
    let x = rect.left() + text_x;
    let below = top + title_galley.size().y + 2.0;
    let color = dim(TEXT.get());
    ui.painter()
        .galley_with_override_text_color(pos2(x, top), title_galley.clone(), color);
    // Dibujado dos veces: el peso «semibold» del original.
    ui.painter()
        .galley_with_override_text_color(pos2(x + 0.5, top), title_galley, color);
    ui.painter()
        .galley_with_override_text_color(pos2(x, below), hint_galley, dim(MUTED.get()));
    if enabled {
        let at = pos2(rect.right() - 20.0, rect.center().y);
        chevron(ui.painter(), at, false, MUTED.get());
    }
    enabled && response.clicked()
}

#[cfg(test)]
#[path = "../../../../tests/widgets/features/tutti/choice.rs"]
mod tests;
