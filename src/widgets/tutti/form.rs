//! Formulario de creación de hooks, steering y skills: una vista en la zona del editor con el estilo de
//! `FieldsFormView` de la app anterior (campos `bg-ov/4`, selector con menú, botones «Cancelar» y de acción).

use eframe::egui::{
    self, Align, Align2, FontId, Key, Layout, Popup, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Ui, pos2, text::LayoutJob, vec2,
};

use crate::functions::tutti::forms::{Form, Input, heading, note, submit_label};
use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, DANGER, LINE, MUTED, TEXT, overlay};

pub enum Outcome {
    Editing,
    Submit,
    Cancel,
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
    ui.visuals_mut().text_cursor.stroke = Stroke::new(2.0, ACCENT);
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
                    let (title, subtitle) = heading(form.section, dir);
                    ui.label(RichText::new(title).size(17.0).strong().color(TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(subtitle).size(12.0).color(MUTED));
                    ui.add_space(16.0);
                    for f in form.fields() {
                        if !form.visible(f.key) {
                            continue;
                        }
                        let bad = problem.filter(|p| p.0 == f.key);
                        ui.label(RichText::new(f.label).size(11.0).color(MUTED));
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
                                let hint = RichText::new(*hint).color(MUTED.gamma_multiply(0.7));
                                let response = ui.add(
                                    edit.hint_text(hint)
                                        .desired_width(width)
                                        .font(FontId::proportional(12.0))
                                        .text_color(TEXT)
                                        .frame(
                                            egui::Frame::NONE
                                                .fill(overlay(FIELD_FILL))
                                                .corner_radius(6.0),
                                        )
                                        .margin(egui::Margin::symmetric(12, 8)),
                                );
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
                            ui.label(RichText::new(message).size(10.0).color(DANGER));
                        } else if !f.hint.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(f.hint).size(10.0).color(MUTED));
                        }
                        ui.add_space(12.0); // `mb-3`
                    }
                    if let Some(text) = note(form.section) {
                        ui.label(RichText::new(text).size(10.0).color(MUTED));
                        ui.add_space(12.0);
                    }
                    if let Some(error) = &form.error {
                        ui.label(RichText::new(error).size(11.0).color(DANGER));
                        ui.add_space(8.0);
                    }
                    ui.add_space(8.0);
                    // Botones a la derecha: «Cancelar» (texto) y el de acción (relleno de acento).
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if action_button(ui, submit_label(form.section)) {
                            outcome = Outcome::Submit;
                        }
                        if cancel_button(ui, "Cancelar") {
                            outcome = Outcome::Cancel;
                        }
                    });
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

/// `ring-1 ring-danger/70`.
fn ring(ui: &Ui, rect: egui::Rect) {
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, DANGER.gamma_multiply(0.7)),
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
    let name = ui
        .painter()
        .layout_no_wrap(shown.1.to_owned(), FontId::proportional(12.0), TEXT);
    let y = rect.center().y - name.size().y / 2.0;
    let x = rect.left() + 12.0;
    let w = name.size().x;
    ui.painter().galley(pos2(x, y), name.clone(), TEXT);
    ui.painter().galley(pos2(x + 0.5, y), name, TEXT); // medio peso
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
            MUTED,
        );
    chevron(
        ui.painter(),
        pos2(rect.right() - 16.0, rect.center().y),
        !open,
        MUTED,
    );
    let _ = key;
    let mut picked = None;
    Popup::menu(&resp).width(width.max(300.0)).show(|ui| {
        for (value, name, detail) in options {
            let mut job = LayoutJob::default();
            job.append(
                name,
                0.0,
                egui::TextFormat::simple(FontId::proportional(12.0), TEXT),
            );
            job.append(
                detail,
                10.0,
                egui::TextFormat::simple(FontId::proportional(11.0), MUTED),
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
        .rect_stroke(rect, 8.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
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
            ui.painter().rect_filled(r, 6.0, ACCENT_BG);
        }
        let color = if selected {
            ACCENT
        } else if resp.hovered() {
            TEXT
        } else {
            MUTED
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
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), MUTED);
    let (rect, resp) = ui.allocate_exact_size(g.size() + vec2(24.0, 12.0), Sense::click());
    let color = if resp.hovered() { TEXT } else { MUTED };
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, color);
    resp.clicked()
}

/// `rounded-lg bg-accent px-4 py-1.5 text-[12px] font-medium text-bg hover:brightness-110`.
fn action_button(ui: &mut Ui, label: &str) -> bool {
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), BG);
    let (rect, resp) = ui.allocate_exact_size(g.size() + vec2(32.0, 12.0), Sense::click());
    let fill = if resp.hovered() {
        ACCENT.gamma_multiply(1.1)
    } else {
        ACCENT
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let at = rect.center() - g.size() / 2.0;
    ui.painter().galley(at, g.clone(), BG);
    ui.painter().galley(at + vec2(0.5, 0.0), g, BG);
    resp.clicked()
}
