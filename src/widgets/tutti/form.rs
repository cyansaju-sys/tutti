//! Formulario de creación de hooks, steering y skills: una vista en la zona del editor con el estilo de
//! `FieldsFormView` de la app anterior (campos `bg-ov/4`, selector con menú, botones «Cancelar» y de acción).

use eframe::egui::{
    self, Align, Align2, FontId, Key, Layout, Popup, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Ui, pos2, text::LayoutJob, vec2,
};

use super::parts::{Chip, NO_AGENT, chip};
use crate::functions::tutti::Section;
use crate::functions::tutti::forms::{Form, Input, choice_hint, note};
use crate::ui::glyphs::chevron;
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, DANGER, LINE, MUTED, TEXT, overlay};

pub enum Outcome {
    Editing,
    Submit,
    Cancel,
    /// Crear de golpe los tres archivos base de steering.
    Foundation,
}

/// `max-w-2xl`.
const MAX_WIDTH: f32 = 672.0;
/// `FIELD`: `rounded-md bg-ov/[0.04] px-3 py-2 text-[12px]`.
const FIELD_FILL: u8 = 10;
const FIELD_HOVER: u8 = 18;

pub fn show(ui: &mut Ui, form: &mut Form, dir: &str) -> Outcome {
    let mut outcome = Outcome::Editing;
    let mut first = form.focus_first;
    form.focus_first = false;
    // El cursor de escritura va en el color de acento (`caret-accent`).
    ui.visuals_mut().text_cursor.stroke = Stroke::new(2.0, ACCENT.get());
    let problem = if form.tried { form.problem() } else { None };

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // `px-6 py-6` y `mx-auto max-w-2xl`.
            let width = (ui.available_width() - 48.0).clamp(160.0, MAX_WIDTH);
            let left = ((ui.available_width() - width) / 2.0).max(24.0);
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    let (title, subtitle) = form.heading(dir);
                    ui.label(RichText::new(title).size(17.0).strong().color(TEXT.get()));
                    ui.add_space(4.0);
                    ui.label(RichText::new(subtitle).size(12.0).color(MUTED.get()));
                    ui.add_space(16.0);
                    for f in form.fields() {
                        if !form.visible(f.key) {
                            continue;
                        }
                        let bad = problem.filter(|p| p.0 == f.key);
                        ui.label(RichText::new(f.label).size(11.0).color(MUTED.get()));
                        ui.add_space(4.0);
                        match &f.input {
                            Input::Text(hint) | Input::Long(hint) => {
                                let long = matches!(f.input, Input::Long(_));
                                let value = form.value_mut(f.key);
                                let edit = if long {
                                    TextEdit::multiline(value).desired_rows(3)
                                } else {
                                    TextEdit::singleline(value)
                                };
                                let response =
                                    ui.add(input::styled(edit, hint).desired_width(width));
                                if bad.is_some() {
                                    ring(ui, response.rect);
                                }
                                if first {
                                    response.request_focus();
                                    first = false;
                                }
                            }
                            Input::Select(options) => {
                                let current = form.get(f.key).to_owned();
                                if let Some(value) =
                                    select(ui, f.key, options, &current, width, bad.is_some())
                                {
                                    *form.value_mut(f.key) = value;
                                }
                            }
                            Input::Choice(options) => {
                                if let Some(value) =
                                    radio(ui, options, form.get(f.key), width, bad.is_some())
                                {
                                    *form.value_mut(f.key) = value;
                                }
                            }
                        }
                        if let Some((_, message)) = bad {
                            ui.add_space(4.0);
                            ui.label(RichText::new(message).size(10.0).color(DANGER.get()));
                        } else if let Some(hint) = choice_hint(f.key, form.get(f.key))
                            .or_else(|| (!f.hint.is_empty()).then_some(f.hint))
                        {
                            ui.add_space(4.0);
                            ui.label(RichText::new(hint).size(10.0).color(MUTED.get()));
                        }
                        ui.add_space(12.0); // `mb-3`
                    }
                    if let Some(text) = note(form.section) {
                        ui.label(RichText::new(text).size(10.0).color(MUTED.get()));
                        ui.add_space(12.0);
                    }
                    if let Some(error) = &form.error {
                        ui.label(RichText::new(error).size(11.0).color(DANGER.get()));
                        ui.add_space(8.0);
                    }
                    ui.add_space(8.0);
                    // Botones a la derecha: «Cancelar» (texto) y el de acción (relleno de acento).
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if action_button(ui, form.submit_label()) {
                            outcome = Outcome::Submit;
                        }
                        if cancel_button(ui, "Cancelar") {
                            outcome = Outcome::Cancel;
                        }
                    });
                    if form.section == Section::Steering && foundation_box(ui) {
                        outcome = Outcome::Foundation;
                    }
                });
            });
            ui.add_space(24.0);
        });
    let (esc, submit) = ui.input(|i| {
        (
            i.key_pressed(Key::Escape),
            i.key_pressed(Key::Enter) && i.modifiers.command,
        )
    });
    if esc {
        Outcome::Cancel
    } else if submit {
        Outcome::Submit
    } else {
        outcome
    }
}

/// Los tres archivos base, aparte del formulario. Devuelve si se pidió crearlos.
fn foundation_box(ui: &mut Ui) -> bool {
    ui.add_space(32.0);
    egui::Frame::NONE
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(8)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Archivos base").size(13.0).strong().color(TEXT.get()));
            ui.add_space(4.0);
            ui.label(
                RichText::new("Crea product.md (el producto), tech.md (la tecnología) y structure.md (la estructura): los tres se entregan siempre.")
                    .size(12.0)
                    .color(MUTED.get()),
            );
            ui.add_space(10.0);
            // Sin agentes integrados no se les puede pedir que los rellenen.
            ui.label(RichText::new(NO_AGENT).size(11.0).color(MUTED.get()));
            ui.add_space(10.0);
            chip(ui, "Crear los tres archivos", None, Chip::Outline, true, "")
        })
        .inner
}

/// `ring-1 ring-danger/70`.
fn ring(ui: &Ui, rect: egui::Rect) {
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, DANGER.get().gamma_multiply(0.7)),
        StrokeKind::Outside,
    );
}

/// Desplegable: el nombre en medio peso, la explicación apagada y la flecha a la derecha; el menú sale debajo.
fn select(
    ui: &mut Ui,
    key: &str,
    options: &[(&'static str, &'static str, &'static str)],
    current: &str,
    width: f32,
    bad: bool,
) -> Option<String> {
    let shown = options
        .iter()
        .find(|o| o.0 == current)
        .unwrap_or(&options[0]);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&resp));
    let fill = if resp.hovered() || open {
        FIELD_HOVER
    } else {
        FIELD_FILL
    };
    ui.painter().rect_filled(rect, 6.0, overlay(fill));
    if bad {
        ring(ui, rect);
    }
    let name =
        ui.painter()
            .layout_no_wrap(shown.1.to_owned(), FontId::proportional(12.0), TEXT.get());
    let y = rect.center().y - name.size().y / 2.0;
    let x = rect.left() + 12.0;
    let w = name.size().x;
    ui.painter().galley(pos2(x, y), name.clone(), TEXT.get());
    ui.painter().galley(pos2(x + 0.5, y), name, TEXT.get()); // medio peso
    let detail_x = x + w + 8.0;
    ui.painter()
        .with_clip_rect(egui::Rect::from_min_max(
            pos2(detail_x, rect.top()),
            pos2(rect.right() - 30.0, rect.bottom()),
        ))
        .text(
            pos2(detail_x, rect.center().y),
            Align2::LEFT_CENTER,
            shown.2,
            FontId::proportional(12.0),
            MUTED.get(),
        );
    chevron(
        ui.painter(),
        pos2(rect.right() - 16.0, rect.center().y),
        !open,
        MUTED.get(),
    );
    let _ = key;
    let mut picked = None;
    Popup::menu(&resp).width(width.max(300.0)).show(|ui| {
        for (value, name, detail) in options {
            let mut job = LayoutJob::default();
            job.append(
                name,
                0.0,
                egui::TextFormat::simple(FontId::proportional(12.0), TEXT.get()),
            );
            job.append(
                detail,
                10.0,
                egui::TextFormat::simple(FontId::proportional(11.0), MUTED.get()),
            );
            if ui.selectable_label(current == *value, job).clicked() {
                picked = Some((*value).to_owned());
            }
        }
    });
    picked
}

/// Control segmentado: `rounded-lg border border-line p-0.5`, cada opción a partes iguales.
fn radio(
    ui: &mut Ui,
    options: &[(&'static str, &'static str)],
    current: &str,
    width: f32,
    bad: bool,
) -> Option<String> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, LINE.get()), StrokeKind::Inside);
    if bad {
        ring(ui, rect);
    }
    let inner = rect.shrink(3.0);
    let each = (inner.width() - 4.0 * (options.len() as f32 - 1.0)) / options.len() as f32;
    let mut picked = None;
    for (i, (value, label)) in options.iter().enumerate() {
        let r = egui::Rect::from_min_size(
            pos2(inner.left() + i as f32 * (each + 4.0), inner.top()),
            vec2(each, inner.height()),
        );
        let resp = ui.interact(
            r,
            ui.scope_id().with(("tutti-radio", *value)),
            Sense::click(),
        );
        let selected = current == *value;
        if selected {
            ui.painter().rect_filled(r, 6.0, ACCENT_BG.get());
        }
        let color = if selected {
            ACCENT.get()
        } else if resp.hovered() {
            TEXT.get()
        } else {
            MUTED.get()
        };
        let g = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), FontId::proportional(12.0), color);
        let at = r.center() - g.size() / 2.0;
        ui.painter().galley(at, g.clone(), color);
        if selected {
            ui.painter().galley(at + vec2(0.5, 0.0), g, color); // font-medium
        }
        if resp.clicked() {
            picked = Some((*value).to_owned());
        }
    }
    picked
}

/// `rounded-lg px-3 py-1.5 text-[12px] text-muted hover:text-text`.
fn cancel_button(ui: &mut Ui, label: &str) -> bool {
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), MUTED.get());
    let (rect, resp) = ui.allocate_exact_size(g.size() + vec2(24.0, 12.0), Sense::click());
    let color = if resp.hovered() {
        TEXT.get()
    } else {
        MUTED.get()
    };
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, color);
    resp.clicked()
}

/// `rounded-lg bg-accent px-4 py-1.5 text-[12px] font-medium text-bg hover:brightness-110`.
fn action_button(ui: &mut Ui, label: &str) -> bool {
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), BG.get());
    let (rect, resp) = ui.allocate_exact_size(g.size() + vec2(32.0, 12.0), Sense::click());
    let fill = if resp.hovered() {
        ACCENT.get().gamma_multiply(1.1)
    } else {
        ACCENT.get()
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let at = rect.center() - g.size() / 2.0;
    ui.painter().galley(at, g.clone(), BG.get());
    ui.painter().galley(at + vec2(0.5, 0.0), g, BG.get());
    resp.clicked()
}
