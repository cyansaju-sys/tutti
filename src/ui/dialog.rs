//! El diálogo de la app anterior (`Modal.tsx`), para reutilizarlo: tarjeta centrada sobre un velo,
//! que se cierra con Esc o al pulsar fuera, con sus botones, campos y la pregunta de confirmación.

use eframe::egui::{
    self, Align, Color32, FontId, Id, Layout, Margin, Rect, Response, RichText, Role, Sense,
    Stroke, StrokeKind, Ui, WidgetInfo, epaint::Shadow, pos2, vec2,
};

use crate::i18n::t;
use crate::ui::input;
use crate::ui::theme::{ACCENT, BG, DANGER, MUTED, POP, TEXT, overlay, shadow};

const RADIUS: u8 = 12;

/// Solo la tarjeta y el velo. Devuelve lo que dé `add` y si hay que cerrar (Esc o clic fuera).
pub fn frame<R>(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    margin: Margin,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let card = egui::Frame::NONE
        .fill(POP.get())
        .stroke(Stroke::new(1.0, overlay(15)))
        .corner_radius(RADIUS)
        .shadow(Shadow {
            offset: [0, 18],
            blur: 40,
            spread: 0,
            color: shadow(170),
        })
        .inner_margin(margin);
    let response = egui::Modal::new(Id::unique(id))
        .frame(card)
        .backdrop_color(Color32::from_black_alpha(31))
        .show(ctx, |ui| {
            ui.set_width(width - margin.sum().x);
            add(ui)
        });
    let close = response.should_close();
    (response.inner, close)
}

/// Diálogo completo: cabecera con título y × (si hay título) y el cuerpo con sus márgenes.
/// Devuelve si hay que cerrarlo.
pub fn show(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    title: Option<&str>,
    add: impl FnOnce(&mut Ui),
) -> bool {
    let (crossed, dismissed) = frame(ctx, id, width, Margin::ZERO, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let crossed = title.is_some_and(|t| header(ui, t));
        egui::Frame::NONE
            .inner_margin(Margin {
                left: 18,
                right: 18,
                top: if title.is_some() { 14 } else { 20 },
                bottom: 16,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, 12.0);
                add(ui);
            });
        crossed
    });
    crossed || dismissed
}

/// Título a la izquierda y × a la derecha; devuelve si se pulsó la ×.
fn header(ui: &mut Ui, title: &str) -> bool {
    ui.add_space(16.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let galley =
        ui.painter()
            .layout_no_wrap(title.to_owned(), FontId::proportional(13.0), TEXT.get());
    let at = pos2(row.left() + 20.0, row.center().y - galley.size().y / 2.0);
    // Dibujado dos veces: el peso «medium» del original.
    ui.painter().galley(at, galley.clone(), TEXT.get());
    ui.painter().galley(at + vec2(0.4, 0.0), galley, TEXT.get());

    let r = Rect::from_center_size(pos2(row.right() - 26.0, row.center().y), vec2(24.0, 24.0));
    let response = ui.interact(r, ui.scope_id().with("dialog-close"), Sense::click());
    let color = if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(r, 6.0, overlay(15));
        TEXT.get()
    } else {
        MUTED.get()
    };
    let stroke = Stroke::new(1.3, color);
    for d in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
        ui.painter()
            .line_segment([r.center() - d, r.center() + d], stroke);
    }
    response.on_hover_text(t("title.close")).clicked()
}

/// Texto explicativo del cuerpo.
pub fn text(ui: &mut Ui, text: impl Into<String>) {
    let text = RichText::new(text.into()).size(12.0).color(MUTED.get());
    ui.add(egui::Label::new(text).wrap());
}

/// Campo de texto de una línea.
pub fn field(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(input::single(value, hint))
}

/// La fila de botones, pegada a la derecha. Se añaden de derecha a izquierda: primero el principal.
pub fn actions<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 28.0),
        Layout::right_to_left(Align::Center),
        add,
    )
    .inner
}

#[derive(Clone, Copy)]
pub enum Kind {
    /// Relleno de acento: la acción principal.
    Primary,
    /// Solo texto: cancelar y alternativas.
    Ghost,
    /// Algo que descarta o reescribe.
    Danger,
}

pub fn button(ui: &mut Ui, label: &str, kind: Kind, enabled: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(12.0),
        Color32::PLACEHOLDER,
    );
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(28.0, 12.0), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let focus = response.has_focus();
    let hot = enabled && (response.hovered() || focus);
    let (mut fill, mut color) = match kind {
        Kind::Primary => (ACCENT.get(), BG.get()),
        Kind::Ghost => (
            if hot {
                overlay(15)
            } else {
                Color32::TRANSPARENT
            },
            if hot { TEXT.get() } else { MUTED.get() },
        ),
        Kind::Danger => (
            DANGER.get().gamma_multiply(if hot { 0.28 } else { 0.18 }),
            DANGER.get(),
        ),
    };
    if !enabled {
        fill = fill.gamma_multiply(0.5);
        color = color.gamma_multiply(0.7);
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, fill);
    if hot && matches!(kind, Kind::Primary) {
        painter.rect_filled(rect, 8.0, overlay(35));
    }
    if focus {
        painter.rect_stroke(
            rect.expand(2.0),
            10.0,
            Stroke::new(1.0, ACCENT.get().gamma_multiply(0.6)),
            StrokeKind::Inside,
        );
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Opción a todo lo ancho: un nombre y qué hace.
pub fn option(ui: &mut Ui, name: &str, note: &str, danger: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let hot = response.hovered() || response.has_focus();
    let (fill, color, note_color) = if danger {
        (
            DANGER.get().gamma_multiply(if hot { 0.24 } else { 0.14 }),
            DANGER.get(),
            DANGER.get(),
        )
    } else {
        (overlay(if hot { 23 } else { 13 }), TEXT.get(), MUTED.get())
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, fill);
    let at = pos2(rect.left() + 14.0, rect.center().y);
    let drawn = painter.text(
        at,
        egui::Align2::LEFT_CENTER,
        name,
        FontId::proportional(12.0),
        color,
    );
    painter.text(
        pos2(drawn.right() + 8.0, at.y),
        egui::Align2::LEFT_CENTER,
        note,
        FontId::proportional(12.0),
        note_color,
    );
    response.clicked()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Accept,
    /// El botón de en medio («No guardar»).
    Alternative,
    Cancel,
}

/// Una pregunta pendiente. Quien pregunta la guarda y llama a `show` cada fotograma hasta que conteste.
pub struct Confirm {
    title: Option<String>,
    message: String,
    accept: String,
    alternative: Option<String>,
    danger: bool,
    /// Recién abierta: el foco va a «Cancelar», para que un Enter por descuido no confirme.
    fresh: bool,
}

impl Confirm {
    pub fn new(message: impl Into<String>, accept: impl Into<String>) -> Self {
        Self {
            title: None,
            message: message.into(),
            accept: accept.into(),
            alternative: None,
            danger: false,
            fresh: true,
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn alternative(mut self, label: impl Into<String>) -> Self {
        self.alternative = Some(label.into());
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let fresh = std::mem::take(&mut self.fresh);
        let mut answer = None;
        let width = if self.title.is_some() { 420.0 } else { 400.0 };
        let closed = show(ctx, "confirm", width, self.title.as_deref(), |ui| {
            ui.spacing_mut().item_spacing.y = 16.0;
            if self.title.is_some() {
                text(ui, self.message.as_str());
            } else {
                let message = RichText::new(&self.message).size(13.0).color(TEXT.get());
                ui.add(egui::Label::new(message).wrap());
            }
            actions(ui, |ui| {
                let kind = if self.danger {
                    Kind::Danger
                } else {
                    Kind::Primary
                };
                if button(ui, &self.accept, kind, true).clicked() {
                    answer = Some(Answer::Accept);
                }
                if let Some(label) = &self.alternative
                    && button(ui, label, Kind::Ghost, true).clicked()
                {
                    answer = Some(Answer::Alternative);
                }
                let cancel = button(ui, t("dlg.cancel"), Kind::Ghost, true);
                if fresh {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    answer = Some(Answer::Cancel);
                }
            });
        });
        if fresh {
            // El foco recién pedido se ve en el siguiente fotograma.
            ctx.request_repaint();
        }
        answer.or(closed.then_some(Answer::Cancel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un fotograma con las teclas dadas; devuelve lo que contestó el diálogo.
    fn frame_with(
        ctx: &egui::Context,
        question: &mut Confirm,
        keys: &[egui::Key],
    ) -> Option<Answer> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
            events: keys
                .iter()
                .map(|&key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect(),
            ..Default::default()
        };
        let mut answer = None;
        let mut output = ctx.run_ui(input, |ui| answer = question.show(ui.ctx()));
        // Sin pantalla no hay quien suba las texturas.
        output.textures_delta.clear();
        answer
    }

    fn answer_to(key: egui::Key) -> Option<Answer> {
        let ctx = egui::Context::default();
        let mut question = Confirm::new("¿Borrar?", "Borrar").danger();
        for _ in 0..3 {
            assert_eq!(frame_with(&ctx, &mut question, &[]), None);
        }
        frame_with(&ctx, &mut question, &[key])
    }

    #[test]
    fn enter_and_escape_cancel_by_default() {
        assert_eq!(answer_to(egui::Key::Enter), Some(Answer::Cancel));
        assert_eq!(answer_to(egui::Key::Escape), Some(Answer::Cancel));
    }
}
