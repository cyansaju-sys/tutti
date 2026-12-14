//! Historial de un archivo: búsqueda arriba y, por commit, el mensaje, el autor y las acciones.

use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Id, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2,
};

use crate::functions::git::history::Commit;
use crate::i18n::{t, tv};
use crate::ui::input;
use crate::ui::theme::{ACCENT, DANGER, MUTED, TEXT, overlay};

const ROW: f32 = 62.0;

/// Lo que se pidió hacer en la lista.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// Ver lo que cambió el commit en el archivo.
    Open,
    CopyHash,
    Soft,
    Hard,
    Tag,
    Branch,
    Refresh,
}

/// Dibuja la lista; devuelve la acción y el índice del commit al que se refiere.
pub fn show(ui: &mut Ui, commits: &[Commit], query: &mut String) -> Option<(usize, Action)> {
    let mut picked = None;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.add_sized(
            [(ui.available_width() - 190.0).max(120.0), 28.0],
            input::slim(query, t("fl.search")),
        );
        if text_button(ui, t("fl.clear"), TEXT.get()) {
            query.clear();
        }
        if text_button(ui, t("fl.refresh"), TEXT.get()) {
            picked = Some((0, Action::Refresh));
        }
    });
    ui.add_space(6.0);

    let needle = query.trim().to_lowercase();
    let shown: Vec<usize> = (0..commits.len())
        .filter(|&n| {
            let c = &commits[n];
            needle.is_empty()
                || c.subject.to_lowercase().contains(&needle)
                || c.author.to_lowercase().contains(&needle)
                || c.hash.starts_with(&needle)
        })
        .collect();
    if shown.is_empty() {
        ui.centered_and_justified(|ui| {
            let text = if commits.is_empty() {
                t("git.noFileLog")
            } else {
                t("fl.noMatch")
            };
            ui.label(RichText::new(text).size(12.0).color(MUTED.get()));
        });
        return picked;
    }
    ScrollArea::vertical()
        .id_salt("file-log")
        .auto_shrink([false, false])
        .show_rows(ui, ROW, shown.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &n in &shown[range] {
                if let Some(action) = row(ui, n, &commits[n]) {
                    picked = Some((n, action));
                }
            }
        });
    picked
}

fn row(ui: &mut Ui, n: usize, commit: &Commit) -> Option<Action> {
    let mut action = None;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, overlay(8));
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        action = Some(Action::Open);
    }
    let painter = ui.painter_at(rect);
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        eframe::egui::Stroke::new(1.0, overlay(12)),
    );
    painter.text(
        pos2(rect.left() + 14.0, rect.top() + 18.0),
        Align2::LEFT_CENTER,
        &commit.subject,
        FontId::proportional(13.5),
        TEXT.get(),
    );
    let when = tv(
        "fl.when",
        &[("author", &commit.author), ("date", &commit.date)],
    );
    painter.text(
        pos2(rect.left() + 14.0, rect.top() + 38.0),
        Align2::LEFT_CENTER,
        when,
        FontId::proportional(11.5),
        MUTED.get(),
    );

    // Las acciones, pegadas abajo a la derecha, de derecha a izquierda.
    let font = FontId::proportional(11.0);
    let mut x = rect.right() - 10.0;
    for (label, which, color) in [
        (t("fl.branch"), Action::Branch, ACCENT.get()),
        (t("fl.tag"), Action::Tag, ACCENT.get()),
        (t("fl.hard"), Action::Hard, DANGER.get()),
        (t("fl.soft"), Action::Soft, ACCENT.get()),
    ] {
        let (clicked, width) = chip(ui, n, x, rect, label, &font, color);
        if clicked {
            action = Some(which);
        }
        x -= width + 2.0;
    }
    let (clicked, width) = chip(ui, n, x, rect, "⧉", &font, MUTED.get());
    if clicked {
        action = Some(Action::CopyHash);
    }
    x -= width + 4.0;
    painter.text(
        pos2(x, rect.bottom() - 13.0),
        Align2::RIGHT_CENTER,
        commit.short(),
        FontId::monospace(11.5),
        TEXT.get(),
    );
    action
}

/// Botón de texto pequeño pegado a `x` por la derecha, en la línea de abajo de la fila.
fn chip(
    ui: &mut Ui,
    n: usize,
    x: f32,
    row: Rect,
    text: &str,
    font: &FontId,
    color: Color32,
) -> (bool, f32) {
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x
        + 12.0;
    let rect = Rect::from_min_max(
        pos2(x - width, row.bottom() - 24.0),
        pos2(x, row.bottom() - 4.0),
    );
    let response = ui
        .interact(rect, Id::unique(("file-log-chip", n, text)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(rect, 3.0, overlay(20));
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font.clone(),
        color,
    );
    (response.clicked(), width)
}

fn text_button(ui: &mut Ui, text: &str, color: Color32) -> bool {
    let font = FontId::proportional(12.0);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x
        + 20.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let fill = if response.hovered() {
        overlay(22)
    } else {
        overlay(12)
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
