//! La lista de sugerencias junto al cursor: ↑ ↓ para elegir, Enter o Tab para aceptar, Esc para
//! cerrar y Ctrl+Espacio para pedirla.

use std::ops::Range;

use eframe::egui::text::{CCursor, CCursorRange, CharIndex};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Event, EventFilter, FontId, Id, Image, Key, Modifiers,
    Order, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

use crate::functions::editor::complete;
use crate::ui::theme::{ACCENT_BG, LINE, MUTED, PANEL, TEXT};

#[derive(Default)]
pub struct Popup {
    /// Dónde empieza la palabra que se está completando.
    start: Option<usize>,
    explicit: bool,
    range: Range<usize>,
    options: Vec<String>,
    selected: usize,
    /// Lo que ocupa la lista, si está a la vista.
    rect: Option<Rect>,
    /// Lo que se pulsó en este fotograma antes de dibujar el texto.
    typed: bool,
    moved: bool,
}

/// El color del icono de una clave, como en la app anterior; en claro, más oscuro para que se lea.
fn property() -> Color32 {
    if crate::ui::theme::is_light() {
        Color32::from_rgb(0x1f, 0x5f, 0xd1)
    } else {
        Color32::from_rgb(0x75, 0xbe, 0xff)
    }
}
const ROW_HEIGHT: f32 = 23.0;

/// Una opción: su icono (de clave en JSON, de texto en el resto) y la palabra.
fn row(ui: &mut Ui, option: &str, json: bool, selected: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 0.0, ACCENT_BG.get());
    }
    let (icon, tint) = if json {
        (
            egui::include_image!("../../../../assets/menu/cube.svg"),
            property(),
        )
    } else {
        (
            egui::include_image!("../../../../assets/menu/text_fields.svg"),
            MUTED.get(),
        )
    };
    let center = pos2(rect.left() + 18.0, rect.center().y);
    Image::new(icon)
        .tint(tint)
        .paint_at(ui, Rect::from_center_size(center, vec2(16.0, 16.0)));
    ui.painter_at(rect).text(
        pos2(rect.left() + 36.0, rect.center().y),
        Align2::LEFT_CENTER,
        option,
        FontId::monospace(12.0),
        TEXT.get(),
    );
    response
}

/// El carácter en el que cae el byte `at`.
fn chars(text: &str, at: usize) -> usize {
    text[..at].chars().count()
}

impl Popup {
    /// ¿Se pidió con Ctrl+Espacio?
    pub fn explicit(&self) -> bool {
        self.explicit
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Antes del texto: se queda con las teclas de la lista y, si se acepta, hace el cambio.
    /// Devuelve si el texto cambió.
    pub fn before(&mut self, ui: &mut Ui, id: Id, text: &mut String) -> bool {
        if !ui.memory(|m| m.has_focus(id)) {
            return false;
        }
        let open = self.rect.is_some();
        let mut accept = false;
        let mut dismiss = false;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::CTRL, Key::Space) {
                self.explicit = true;
            }
            if open {
                let count = self.options.len().max(1);
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    self.selected = (self.selected + 1) % count;
                    self.moved = true;
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    self.selected = (self.selected + count - 1) % count;
                    self.moved = true;
                }
                accept = i.consume_key(Modifiers::NONE, Key::Enter)
                    || i.consume_key(Modifiers::NONE, Key::Tab);
                dismiss = i.consume_key(Modifiers::NONE, Key::Escape);
            }
            self.typed = i.events.iter().any(|e| matches!(e, Event::Text(_)));
        });
        if dismiss {
            self.close();
        }
        accept && self.accept(ui, id, text, self.selected)
    }

    /// Con la lista abierta, Escape la cierra en vez de sacar el teclado del texto.
    pub fn filter(&self) -> EventFilter {
        EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: self.rect.is_some(),
        }
    }

    fn accept(&mut self, ui: &Ui, id: Id, text: &mut String, index: usize) -> bool {
        let Some(option) = self.options.get(index).cloned() else {
            return false;
        };
        let range = self.range.clone();
        self.close();
        if text.get(range.clone()).is_none() {
            return false;
        }
        text.replace_range(range.clone(), &option);
        let cursor = CCursor::new(CharIndex(chars(text, range.start + option.len())));
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
        state.store(ui.ctx(), id);
        ui.memory_mut(|m| m.request_focus(id));
        true
    }

    /// Después del texto. `cursor` en bytes y `at`, bajo qué punto de la pantalla va la lista.
    /// Devuelve si se aceptó algo con el ratón.
    #[allow(clippy::too_many_arguments)]
    pub fn after(
        &mut self,
        ui: &mut Ui,
        id: Id,
        text: &mut String,
        cursor: Option<usize>,
        json: bool,
        at: Pos2,
        focused: bool,
    ) -> bool {
        let pointer_on = self
            .rect
            .zip(ui.ctx().pointer_interact_pos())
            .is_some_and(|(r, p)| r.contains(p));
        if !focused && !pointer_on {
            self.close();
            return false;
        }
        let found = cursor.and_then(|c| complete::at(text, c, json, self.explicit));
        let Some(found) = found else {
            self.close();
            return false;
        };
        if self.typed || self.explicit {
            if self.start != Some(found.range.start) {
                self.selected = 0;
            }
            self.start = Some(found.range.start);
        }
        // Mover el cursor a otra palabra no la abre.
        if self.start != Some(found.range.start) {
            self.close();
            return false;
        }
        self.range = found.range;
        self.options = found.options;
        self.selected = self.selected.min(self.options.len() - 1);

        let mut clicked = None;
        let moved = std::mem::take(&mut self.moved);
        let area = egui::Area::new(id.with("complete"))
            .order(Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(PANEL.get())
                    .stroke(Stroke::new(1.0, LINE.get()))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(0, 4))
                    .show(ui, |ui| {
                        ui.set_width(260.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (i, option) in self.options.iter().enumerate() {
                                let row = row(ui, option, json, i == self.selected);
                                if moved && i == self.selected {
                                    row.scroll_to_me(None);
                                }
                                if row.clicked() {
                                    clicked = Some(i);
                                }
                            }
                        });
                    });
            });
        self.rect = Some(area.response.rect);
        clicked.is_some_and(|i| self.accept(ui, id, text, i))
    }
}
