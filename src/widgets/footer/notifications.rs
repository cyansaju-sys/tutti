//! El centro de notificaciones, como el de VS Code: una cabecera con sus botones y, debajo, cada
//! aviso con su icono, su texto y su ×.

use eframe::egui::{
    self, Align2, FontId, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke,
    Ui, pos2, vec2,
};

use crate::i18n::t;
use crate::ui::theme::{ACCENT_BG, DANGER, GIT_STAGED, LINE, MUTED, POP, TEXT, overlay};

pub const WIDTH: f32 = 440.0;
const HEADER: f32 = 34.0;
const BUTTON: f32 = 22.0;

pub struct Notice {
    pub error: bool,
    pub text: String,
}

/// Lo que se pulsó en el centro.
pub enum Pick {
    Clear,
    /// «No molestar»: los avisos nuevos no saltan sobre la campana.
    Silence,
    Hide,
    Close(usize),
}

/// La tarjeta que envuelve el centro y el aviso que salta.
pub fn card() -> Frame {
    Frame::NONE
        .fill(POP.get())
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(8.0)
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: crate::ui::theme::shadow(110),
        })
}

pub fn center(ui: &mut Ui, notices: &[Notice], silenced: bool) -> Option<Pick> {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut pick = header(ui, notices.is_empty(), silenced);
    if notices.is_empty() {
        return pick;
    }
    let height = (ui.ctx().content_rect().height() * 0.5).min(340.0);
    ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .show(ui, |ui| {
            for (i, notice) in notices.iter().enumerate() {
                separator(ui);
                if item(ui, notice) {
                    pick = Some(Pick::Close(i));
                }
            }
        });
    pick
}

fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, LINE.get()),
    );
}

/// El título y, a la derecha, ocultar, «No molestar» y borrar todas.
fn header(ui: &mut Ui, empty: bool, silenced: bool) -> Option<Pick> {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
    let title = t(if empty { "notif.empty" } else { "notif.title" });
    ui.painter().text(
        pos2(row.left() + 10.0, row.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0),
        TEXT.get(),
    );
    let mut x = row.right() - 6.0 - BUTTON / 2.0;
    let mut button = |ui: &mut Ui, id: &str, tip: &str, lit: bool, paint: fn(&Ui, Pos2, Stroke)| {
        let rect = Rect::from_center_size(pos2(x, row.center().y), vec2(BUTTON, BUTTON));
        x -= BUTTON + 4.0;
        let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
        if lit || response.hovered() {
            ui.painter().rect_filled(rect, 5.0, overlay(26));
        }
        paint(ui, rect.center(), Stroke::new(1.2, TEXT.get()));
        response.on_hover_text(tip).clicked()
    };
    let mut pick = None;
    if button(ui, "notif-hide", t("notif.hide"), false, chevron_icon) {
        pick = Some(Pick::Hide);
    }
    let tip = t(if silenced {
        "notif.dndOff"
    } else {
        "notif.dndOn"
    });
    if button(ui, "notif-silence", tip, silenced, silence_icon) {
        pick = Some(Pick::Silence);
    }
    if !empty && button(ui, "notif-clear", t("notif.clear"), false, clear_icon) {
        pick = Some(Pick::Clear);
    }
    pick
}

/// Un aviso; devuelve si se pulsó su ×.
pub fn item(ui: &mut Ui, notice: &Notice) -> bool {
    let background = ui.painter().add(Shape::Noop);
    let response = Frame::NONE
        .inner_margin(Margin {
            left: 34,
            right: 34,
            top: 9,
            bottom: 9,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = RichText::new(&notice.text).size(12.5).color(TEXT.get());
            ui.add(egui::Label::new(text).wrap());
        })
        .response;
    let rect = response.rect;
    if ui.rect_contains_pointer(rect) {
        let fill = egui::epaint::RectShape::filled(rect, 0.0, ACCENT_BG.get());
        ui.painter().set(background, fill);
    }
    // Icono y × a la altura de la primera línea.
    let y = rect.top() + 17.0;
    let icon = pos2(rect.left() + 17.0, y);
    if notice.error {
        error_icon(ui, icon);
    } else {
        info_icon(ui, icon);
    }
    let close = Rect::from_center_size(pos2(rect.right() - 17.0, y), vec2(BUTTON, BUTTON));
    // `interact` y no `allocate`: la × no debe mover el sitio del aviso siguiente.
    let button = ui.interact(close, response.id.with("close"), Sense::click());
    if button.hovered() {
        ui.painter().rect_filled(close, 5.0, overlay(26));
    }
    let stroke = Stroke::new(1.2, MUTED.get());
    for d in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
        ui.painter()
            .line_segment([close.center() - d, close.center() + d], stroke);
    }
    button.on_hover_text(t("title.close")).clicked()
}

fn info_icon(ui: &Ui, c: Pos2) {
    let color = GIT_STAGED.get();
    let p = ui.painter();
    p.circle_stroke(c, 6.5, Stroke::new(1.2, color));
    p.circle_filled(c + vec2(0.0, -3.0), 0.9, color);
    p.line_segment(
        [c + vec2(0.0, -0.5), c + vec2(0.0, 3.5)],
        Stroke::new(1.3, color),
    );
}

fn error_icon(ui: &Ui, c: Pos2) {
    let color = DANGER.get();
    let p = ui.painter();
    p.circle_stroke(c, 6.5, Stroke::new(1.2, color));
    for d in [vec2(2.5, 2.5), vec2(2.5, -2.5)] {
        p.line_segment([c - d, c + d], Stroke::new(1.2, color));
    }
}

/// Una flecha hacia abajo.
fn chevron_icon(ui: &Ui, c: Pos2, stroke: Stroke) {
    ui.painter().add(Shape::line(
        vec![
            c + vec2(-4.5, -2.0),
            c + vec2(0.0, 2.5),
            c + vec2(4.5, -2.0),
        ],
        stroke,
    ));
}

/// Una campana tachada.
fn silence_icon(ui: &Ui, c: Pos2, stroke: Stroke) {
    super::bell_icon(ui, c + vec2(0.0, -0.5), stroke.color);
    ui.painter()
        .line_segment([c + vec2(-6.0, -6.0), c + vec2(6.0, 6.0)], stroke);
}

/// Una lista con una × («borrar todas»).
fn clear_icon(ui: &Ui, c: Pos2, stroke: Stroke) {
    let p = ui.painter();
    for (y, right) in [(-4.0, 6.0), (0.0, 1.0), (4.0, 1.0)] {
        p.line_segment([c + vec2(-6.0, y), c + vec2(right, y)], stroke);
    }
    let x = c + vec2(4.5, 2.5);
    for d in [vec2(2.5, 2.5), vec2(2.5, -2.5)] {
        p.line_segment([x - d, x + d], stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, RawInput};

    #[test]
    fn notices_do_not_overlap() {
        let notices: Vec<Notice> = ["largo ".repeat(40), "corto".into()]
            .into_iter()
            .map(|text| Notice { error: false, text })
            .collect();
        let ctx = Context::default();
        let mut rows = Vec::new();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(WIDTH);
            rows = notices
                .iter()
                .map(|notice| {
                    let top = ui.cursor().top();
                    item(ui, notice);
                    (top, ui.cursor().top())
                })
                .collect();
        });
        output.textures_delta.clear();
        let [(top, bottom), (next, _)] = rows[..] else {
            panic!("{rows:?}")
        };
        assert!(
            bottom - top > 45.0,
            "el texto largo ocupa varias líneas: {rows:?}"
        );
        assert!(next >= bottom, "{rows:?}");
    }
}
