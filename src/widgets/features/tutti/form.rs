//! Formulario de creación de hooks, steering y skills: una vista en la zona del editor con el estilo de
//! `FieldsFormView` de la app anterior (campos `bg-ov/4`, selector con menú, botones «Cancelar» y de acción).

use eframe::egui::{
    self, Align, FontId, Key, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
    Ui, pos2, vec2,
};

use super::parts::{Chip, chip};
use super::picker::Picker;
use crate::functions::tutti::Section;
use crate::functions::tutti::forms::{Form, Input, choice_hint, note, text};
use crate::i18n::t;
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, DANGER, LINE, MUTED, TEXT, overlay};
use crate::widgets::layout::menu::{self, SelectStyle};

pub enum Outcome {
    Editing,
    Submit,
    Cancel,
    /// Crear de golpe los tres archivos base de steering.
    Foundation,
}

/// `max-w-2xl`.
const MAX_WIDTH: f32 = 672.0;

/// `picker`: a quién se le pediría rellenar lo creado.
pub fn show(ui: &mut Ui, form: &mut Form, dir: &str, picker: &mut Picker) -> Outcome {
    let mut outcome = Outcome::Editing;
    let mut first = form.focus_first;
    form.focus_first = false;
    // El cursor de escritura va en el color de acento (`caret-accent`).
    ui.visuals_mut().text_cursor.stroke = Stroke::new(2.0, ACCENT.get());
    let problem = if form.tried { form.problem() } else { None };

    ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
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
                        if !f.label.is_empty() {
                            ui.label(RichText::new(text(f.label)).size(11.0).color(MUTED.get()));
                            ui.add_space(4.0);
                        }
                        // Si las instrucciones las redacta el agente, no se escriben aquí.
                        let delegated = f.key == "instructions"
                            && picker.current().is_some()
                            && form.get("useAgent") == "true";
                        match &f.input {
                            Input::Text(hint) | Input::Long(hint) => {
                                let long = matches!(f.input, Input::Long(_));
                                let value = form.value_mut(f.key);
                                let edit = if long {
                                    TextEdit::multiline(value).desired_rows(3)
                                } else {
                                    TextEdit::singleline(value)
                                };
                                let response = ui.add_enabled(
                                    !delegated,
                                    input::styled(edit, text(hint)).desired_width(width),
                                );
                                if bad.is_some() {
                                    ring(ui, response.rect);
                                }
                                if first {
                                    response.request_focus();
                                    first = false;
                                }
                            }
                            Input::AskAgent => {
                                let mut on = form.get(f.key) == "true";
                                let text = if picker.current().is_some() {
                                    t("skf.agent")
                                } else {
                                    t("skf.noAgent")
                                };
                                if checkbox(ui, &mut on, text, picker) {
                                    *form.value_mut(f.key) = on.to_string();
                                }
                            }
                            Input::Select(options) => {
                                let current = form.get(f.key).to_owned();
                                let shown: Vec<_> = options
                                    .iter()
                                    .map(|&(value, name, note)| (value, text(name), text(note)))
                                    .collect();
                                let (response, picked) =
                                    menu::select(ui, &shown, &current, width, SelectStyle::Field);
                                if bad.is_some() {
                                    ring(ui, response.rect);
                                }
                                if let Some(value) = picked {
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
                            .or_else(|| (!f.hint.is_empty()).then(|| text(f.hint)))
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
                        if cancel_button(ui, t("dlg.cancel")) {
                            outcome = Outcome::Cancel;
                        }
                    });
                    if form.section == Section::Steering {
                        let mut on = form.get("askFoundation") != "false";
                        let before = on;
                        if foundation_box(ui, &mut on, picker) {
                            outcome = Outcome::Foundation;
                        }
                        if on != before {
                            *form.value_mut("askFoundation") = on.to_string();
                        }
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
fn foundation_box(ui: &mut Ui, ask: &mut bool, picker: &mut Picker) -> bool {
    ui.add_space(32.0);
    egui::Frame::NONE
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(8)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(t("stf.baseTitle"))
                    .size(13.0)
                    .strong()
                    .color(TEXT.get()),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(t("stf.baseBody"))
                    .size(12.0)
                    .color(MUTED.get()),
            );
            ui.add_space(10.0);
            let text = if picker.current().is_some() {
                t("stf.baseAgent")
            } else {
                t("stf.baseNoAgent")
            };
            checkbox(ui, ask, text, picker);
            ui.add_space(10.0);
            chip(ui, t("stf.baseCreate"), None, Chip::Outline, true, "")
        })
        .inner
}

/// Casilla de pedírselo a un agente y, marcada, a cuál; sin ninguno instalado, apagada.
fn checkbox(ui: &mut Ui, on: &mut bool, text: &str, picker: &mut Picker) -> bool {
    let installed = picker.current().is_some();
    let mut value = *on && installed;
    // El tema deja los controles sin fondo: la casilla necesita que se le vea.
    let changed = ui
        .scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            for state in [
                &mut widgets.noninteractive,
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
            ] {
                state.bg_fill = overlay(20);
                state.bg_stroke = Stroke::new(1.0, LINE.get());
            }
            let label = RichText::new(text).size(12.0).color(TEXT.get());
            ui.add_enabled(installed, egui::Checkbox::new(&mut value, label))
                .changed()
        })
        .inner;
    if changed {
        *on = value;
    }
    if value {
        ui.add_space(6.0);
        picker.show(ui);
    }
    changed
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
        let g =
            ui.painter()
                .layout_no_wrap(text(label).to_owned(), FontId::proportional(12.0), color);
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
