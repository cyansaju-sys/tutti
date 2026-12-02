use eframe::egui::{self, Align2, FontId, Response, Sense, Stroke, Ui, UiKind, vec2};

use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT, overlay};

const ROW_HEIGHT: f32 = 24.0;

/// Botón de la barra («Archivo», «Terminal») que abre un menú flotante con el aspecto de la app anterior:
/// panel oscuro, filas planas de 12 px y el atajo en gris a la derecha.
pub fn dropdown(ui: &mut Ui, label: &str, width: f32, add_items: impl FnOnce(&mut Ui)) {
    // Chip de la barra: rounded-[4px] px-2, texto 12 px gris; al pasar (o con el menú abierto) fondo accent-bg.
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.widgets.hovered.weak_bg_fill = ACCENT_BG;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, MUTED);
        v.widgets.active.weak_bg_fill = ACCENT_BG;
        v.widgets.active.fg_stroke = Stroke::new(1.0, MUTED);
        v.widgets.open.weak_bg_fill = ACCENT_BG;
        v.widgets.open.fg_stroke = Stroke::new(1.0, MUTED);
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(12.0));

        egui::containers::menu::MenuButton::new(label)
            .config(
                egui::containers::menu::MenuConfig::default()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick),
            )
            .ui(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                add_items(ui);
            });
    });
}

/// Una fila del menú: texto a la izquierda y, si lo hay, el atajo a la derecha.
pub fn item(ui: &mut Ui, label: &str, shortcut: Option<&str>, enabled: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW_HEIGHT),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if enabled && response.hovered() {
            painter.rect_filled(rect, 3.0, ACCENT.gamma_multiply(0.3));
        }
        let text = if enabled {
            TEXT
        } else {
            MUTED.gamma_multiply(0.6)
        };
        painter.text(
            rect.left_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            text,
        );
        if let Some(shortcut) = shortcut {
            painter.text(
                rect.right_center() - vec2(12.0, 0.0),
                Align2::RIGHT_CENTER,
                shortcut,
                FontId::proportional(11.0),
                MUTED.gamma_multiply(if enabled { 1.0 } else { 0.6 }),
            );
        }
    }
    if response.clicked() {
        ui.close_kind(UiKind::Menu);
    }
    response
}

/// Línea fina entre grupos de filas (`mx-2 my-1 border-t border-ov/8`).
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(
        rect.x_range().shrink(8.0),
        rect.center().y,
        Stroke::new(1.0, overlay(20)),
    );
}
