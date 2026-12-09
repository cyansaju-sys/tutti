use std::f32::consts::PI;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Galley, Id, ImageSource, Popup, Rect, RectAlign,
    Response, ScrollArea, Sense, Stroke, Ui, UiKind,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, ACCENT_BG_DARK, DANGER, MUTED, TEXT, overlay};

const ROW_HEIGHT: f32 = 28.0;
/// Hueco entre un botón de la barra y su menú, para que empiece por debajo de ella.
const MENU_GAP: f32 = 3.0;

/// Botón de la barra («Archivo», «Terminal») que abre un menú flotante con el aspecto de la app anterior:
/// panel oscuro, filas planas de 12 px y el atajo en gris a la derecha.
pub fn dropdown(ui: &mut Ui, label: &str, width: f32, add_items: impl FnOnce(&mut Ui)) {
    // Chip de la barra: texto 12 px gris; al pasar (o con el menú abierto), fondo de acento oscuro y texto claro.
    // Se recuerda si estaba abierto: el botón se dibuja antes de saberlo.
    let memory = Id::unique(("menu-open", label));
    let was_open = ui.data(|d| d.get_temp::<bool>(memory)).unwrap_or(false);
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        for state in [&mut v.widgets.hovered, &mut v.widgets.active] {
            state.weak_bg_fill = ACCENT_BG_DARK.get();
            state.fg_stroke = Stroke::new(1.0, TEXT.get());
            state.corner_radius = CornerRadius::same(5);
        }
        if was_open {
            v.widgets.inactive = v.widgets.hovered;
        }
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(12.0));
        let response = ui.button(label);

        let shown = egui::Popup::menu(&response)
            .gap(MENU_GAP)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .info(egui::UiStackInfo::new(UiKind::Menu))
            .show(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                add_items(ui);
            });
        let open = shown.is_some();
        if open != was_open {
            ui.data_mut(|d| d.insert_temp(memory, open));
            ui.ctx().request_repaint();
        }
    });
}

/// Una fila del menú: texto a la izquierda y, si lo hay, el atajo a la derecha.
pub fn item(ui: &mut Ui, label: &str, shortcut: Option<&str>, enabled: bool) -> Response {
    row(ui, None, label, shortcut, enabled, TEXT.get(), false)
}

/// Fila de una lista de la que hay una elegida: explicación apagada y marca de verificación.
pub fn checked_item(ui: &mut Ui, label: &str, detail: &str, checked: bool) -> Response {
    row(ui, None, label, Some(detail), true, TEXT.get(), checked)
}

/// Si la fila está resaltada. Hay un solo resalte para el ratón y el teclado: al mover el ratón
/// sobre una fila se le da el foco, y desde ahí siguen las flechas (que mueve egui).
fn highlighted(ui: &Ui, response: &Response) -> bool {
    if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
        response.request_focus();
    }
    response.hovered() || response.has_focus()
}

/// Fila que despliega otra lista a un lado.
pub fn submenu(ui: &mut Ui, label: &str, width: f32, add_items: impl FnOnce(&mut Ui)) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let hot = highlighted(ui, &response);
    // El hueco del resalte va antes que el texto; se rellena al saber si el submenú está abierto.
    let background = ui.painter().add(egui::Shape::Noop);
    let painter = ui.painter();
    painter.text(
        rect.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        TEXT.get(),
    );
    chevron(
        painter,
        rect.right_center() - vec2(12.0, 0.0),
        false,
        MUTED.get(),
    );
    let open = egui::containers::menu::SubMenu::new().show(ui, &response, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        add_items(ui);
    });
    // Con el teclado o el ratón dentro del submenú, su fila sigue marcada.
    if hot || open.is_some() {
        let fill = egui::epaint::RectShape::filled(rect, 8.0, ACCENT.get().gamma_multiply(0.3));
        ui.painter().set(background, fill);
    }
}

/// Fila con su icono delante.
pub fn icon_item(ui: &mut Ui, icon: ImageSource<'_>, label: &str) -> Response {
    row(ui, Some(icon), label, None, true, TEXT.get(), false)
}

/// Fila de algo que borra: en rojo, icono incluido.
pub fn danger_item(ui: &mut Ui, icon: ImageSource<'_>, label: &str) -> Response {
    row(ui, Some(icon), label, None, true, DANGER.get(), false)
}

fn row(
    ui: &mut Ui,
    icon: Option<ImageSource<'_>>,
    label: &str,
    shortcut: Option<&str>,
    enabled: bool,
    color: Color32,
    checked: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW_HEIGHT),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hot = enabled && highlighted(ui, &response);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if hot {
            painter.rect_filled(rect, 8.0, ACCENT.get().gamma_multiply(0.3));
        }
        let text = if enabled {
            color
        } else {
            MUTED.get().gamma_multiply(0.6)
        };
        // El icono (14 px en una caja de 16) y, a 8 px, el texto.
        let indent = if icon.is_some() { 36.0 } else { 12.0 };
        if let Some(source) = icon {
            let center = rect.left_center() + vec2(20.0, 0.0);
            let tint = if color == DANGER.get() {
                DANGER.get()
            } else {
                MUTED.get()
            };
            egui::Image::new(source)
                .tint(tint)
                .paint_at(ui, Rect::from_center_size(center, vec2(14.0, 14.0)));
        }
        painter.text(
            rect.left_center() + vec2(indent, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            text,
        );
        let mut right = rect.right() - 12.0;
        if checked {
            let center = egui::pos2(right - 7.5, rect.center().y);
            egui::Image::new(egui::include_image!("../../../../assets/menu/check.svg"))
                .tint(ACCENT.get())
                .paint_at(ui, Rect::from_center_size(center, vec2(15.0, 15.0)));
            right -= 15.0 + 8.0;
        }
        if let Some(shortcut) = shortcut {
            // Si no cabe entero junto al texto, se corta con puntos suspensivos.
            let label_width = painter
                .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), text)
                .size()
                .x;
            let room = right - (rect.left() + indent + label_width + 8.0);
            let muted = MUTED.get().gamma_multiply(if enabled { 1.0 } else { 0.6 });
            let galley = elided(painter, shortcut, 11.0, muted, room.max(0.0));
            let at = egui::pos2(
                right - galley.size().x,
                rect.center().y - galley.size().y / 2.0,
            );
            painter.galley(at, galley, muted);
        }
    }
    if response.clicked() {
        // Si se eligió con el teclado, esa tecla se gasta aquí: lo que la fila abra (un diálogo,
        // la búsqueda) la tomaría como su respuesta.
        ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            i.consume_key(egui::Modifiers::NONE, egui::Key::Space);
        });
        ui.close_kind(UiKind::Menu);
    }
    response
}

/// Texto en una sola línea, cortado con «…» al llegar a `width`.
fn elided(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), color);
    job.wrap = TextWrapping::truncate_at_width(width);
    painter.layout_job(job)
}

/// Los dos desplegables de la app anterior.
#[derive(Clone, Copy, PartialEq)]
pub enum SelectStyle {
    /// El de los formularios: la opción en medio peso, su explicación y la flecha, que se gira al abrir.
    Field,
    /// El de los ajustes: solo la opción y la doble flecha.
    Compact,
}

/// Desplegable con el aspecto de la app: un campo que abre un menú con la opción elegida marcada.
/// Las opciones son (valor, nombre, explicación). Devuelve el campo y el valor recién elegido.
pub fn select(
    ui: &mut Ui,
    options: &[(&str, &str, &str)],
    current: &str,
    width: f32,
    style: SelectStyle,
) -> (Response, Option<String>) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let shown = options.iter().find(|o| o.0 == current);
    let (name, detail) = shown.map_or((current, ""), |o| (o.1, o.2));
    if ui.is_rect_visible(rect) {
        // `bg-ov/4`, y `bg-ov/7` al pasar o con el menú abierto.
        let hot = open || (ui.is_enabled() && response.hovered());
        ui.painter()
            .rect_filled(rect, 6.0, overlay(if hot { 18 } else { 10 }));
        let end = rect.right() - 12.0 - 16.0 - 8.0;
        let left = rect.left() + 12.0;
        let galley = elided(ui.painter(), name, 12.0, TEXT.get(), end - left);
        let at = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
        let name_width = galley.size().x;
        ui.painter().galley(at, galley.clone(), TEXT.get());
        let arrow = if style == SelectStyle::Field {
            ui.painter().galley(at + vec2(0.5, 0.0), galley, TEXT.get()); // medio peso
            let x = left + name_width + 8.0;
            if !detail.is_empty() && x < end {
                let galley = elided(ui.painter(), detail, 12.0, MUTED.get(), end - x);
                let at = egui::pos2(x, rect.center().y - galley.size().y / 2.0);
                ui.painter().galley(at, galley, MUTED.get());
            }
            egui::Image::new(egui::include_image!(
                "../../../../assets/menu/expand_more.svg"
            ))
            .rotate(if open { PI } else { 0.0 }, vec2(0.5, 0.5))
        } else {
            egui::Image::new(egui::include_image!(
                "../../../../assets/menu/unfold_more.svg"
            ))
        };
        let center = egui::pos2(rect.right() - 20.0, rect.center().y);
        arrow
            .tint(MUTED.get())
            .paint_at(ui, Rect::from_center_size(center, vec2(16.0, 16.0)));
    }

    let min_width = if style == SelectStyle::Field {
        300.0
    } else {
        160.0
    };
    let mut picked = None;
    Popup::menu(&response)
        .align(RectAlign::BOTTOM_END)
        .gap(4.0)
        .info(egui::UiStackInfo::new(UiKind::Menu))
        .show(|ui| {
            // El ancho del menú incluye su relleno (6) y su borde (1) a cada lado.
            ui.set_width(width.max(min_width) - 14.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let max_height = ui.ctx().content_rect().height() * 0.6;
            ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, |ui| {
                    for (value, name, detail) in options {
                        let detail = (!detail.is_empty()).then_some(*detail);
                        let chosen = *value == current;
                        if row(ui, None, name, detail, true, TEXT.get(), chosen).clicked() {
                            picked = Some((*value).to_owned());
                        }
                    }
                });
        });
    (response, picked)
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

#[cfg(test)]
#[path = "../../../../tests/widgets/layout/menu/mod.rs"]
mod tests;
