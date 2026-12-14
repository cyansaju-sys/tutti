//! Comparación en dos columnas: a la izquierda lo anterior y a la derecha lo nuevo.

use eframe::egui::{
    self, Align2, Color32, FontId, Id, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

use crate::functions::git::HunkAction;
use crate::functions::git::diff::{Row, Side};
use crate::i18n::{t, tv};
use crate::ui::theme::{DANGER, LINE, MUTED, OK, TEXT, overlay};

const ROW: f32 = 18.0;
const NUMBERS: f32 = 52.0;
const FONT: f32 = 12.0;

/// Dibuja la comparación. Con `actions`, cada bloque de cambios ofrece esos botones y se
/// devuelve el bloque y la acción que se pulsó.
pub fn show(
    ui: &mut Ui,
    rows: &[Row],
    label: &str,
    actions: &[HunkAction],
) -> Option<(usize, HunkAction)> {
    if rows.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(format!("{} ({label})", t("diff.none")))
                    .size(12.0)
                    .color(MUTED.get()),
            );
        });
        return None;
    }
    // Número de bloque en la primera fila de cada tramo de cambios.
    let mut starts = Vec::with_capacity(rows.len());
    let mut count = 0;
    let mut inside = false;
    for row in rows {
        let change = matches!(row, Row::Change(..));
        starts.push((change && !inside).then(|| {
            count += 1;
            count - 1
        }));
        inside = change;
    }
    let mut picked = None;
    let added = rows
        .iter()
        .filter(|r| matches!(r, Row::Change(_, Some(_))))
        .count();
    let deleted = rows
        .iter()
        .filter(|r| matches!(r, Row::Change(Some(_), _)))
        .count();
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(RichText::new(label).size(10.0).color(MUTED.get()));
        ui.label(
            RichText::new(format!("+{added}"))
                .size(10.0)
                .color(OK.get()),
        );
        ui.label(
            RichText::new(format!("−{deleted}"))
                .size(10.0)
                .color(DANGER.get()),
        );
    });
    ui.spacing_mut().item_spacing.y = 0.0;
    // Solo se dibujan las filas a la vista. Las líneas largas se recortan.
    ScrollArea::vertical()
        .id_salt("diff")
        .auto_shrink([false, false])
        .show_rows(ui, ROW, rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, row) in rows.iter().enumerate().take(range.end).skip(range.start) {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                let (left, right) = rect.split_left_right_at_x(rect.center().x);
                match row {
                    Row::Fold(count) => {
                        ui.painter().rect_filled(rect, 0.0, overlay(8));
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            tv("diff.unchanged", &[("n", &count.to_string())]),
                            FontId::proportional(11.0),
                            MUTED.get(),
                        );
                        continue;
                    }
                    Row::Same(a, b) => {
                        cell(ui, left, Some(a), None, "");
                        cell(ui, right, Some(b), None, "");
                    }
                    Row::Change(a, b) => {
                        let del = a.is_some().then(|| DANGER.get().gamma_multiply(0.16));
                        let add = b.is_some().then(|| OK.get().gamma_multiply(0.14));
                        cell(ui, left, a.as_ref(), del, "−");
                        cell(ui, right, b.as_ref(), add, "+");
                        if let Some(hunk) = starts[n] {
                            let mut x = rect.right() - 8.0;
                            for action in actions.iter().rev() {
                                let (text, color) = match action {
                                    HunkAction::Stage => (t("git.hunkStage"), OK.get()),
                                    HunkAction::Unstage => (t("git.hunkUnstage"), MUTED.get()),
                                    HunkAction::Discard => (t("git.hunkDiscard"), DANGER.get()),
                                };
                                let (button, width) = hunk_button(ui, x, rect, text, color, hunk);
                                if button {
                                    picked = Some((hunk, *action));
                                }
                                x -= width + 6.0;
                            }
                        }
                    }
                }
                ui.painter()
                    .vline(right.left(), rect.y_range(), Stroke::new(1.0, LINE.get()));
            }
        });
    picked
}

/// Botón de texto pequeño pegado a `x` por la derecha; devuelve si se pulsó y su ancho.
fn hunk_button(
    ui: &mut Ui,
    x: f32,
    row: egui::Rect,
    text: &str,
    color: Color32,
    hunk: usize,
) -> (bool, f32) {
    let font = FontId::proportional(10.5);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x
        + 12.0;
    let rect = egui::Rect::from_min_max(
        pos2(x - width, row.top() + 1.0),
        pos2(x, row.bottom() - 1.0),
    );
    let response = ui
        .interact(rect, Id::unique(("hunk", hunk, text)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if response.hovered() {
        overlay(24)
    } else {
        overlay(12)
    };
    ui.painter().rect_filled(rect, 3.0, fill);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    (response.clicked(), width)
}

fn cell(ui: &Ui, rect: egui::Rect, side: Option<&Side>, tint: Option<Color32>, sign: &str) {
    let painter = ui.painter_at(rect);
    let Some((number, text)) = side else {
        painter.rect_filled(rect, 0.0, overlay(5));
        return;
    };
    if let Some(tint) = tint {
        painter.rect_filled(rect, 0.0, tint);
    }
    let font = FontId::monospace(FONT);
    let y = rect.center().y;
    painter.text(
        pos2(rect.left() + 36.0, y),
        Align2::RIGHT_CENTER,
        number,
        font.clone(),
        MUTED.get().gamma_multiply(0.7),
    );
    if tint.is_some() {
        painter.text(
            pos2(rect.left() + 42.0, y),
            Align2::LEFT_CENTER,
            sign,
            font.clone(),
            MUTED.get(),
        );
    }
    painter.text(
        pos2(rect.left() + NUMBERS, y),
        Align2::LEFT_CENTER,
        text.replace('\t', "    "),
        font,
        TEXT.get(),
    );
}
