//! El texto gris de una sugerencia en el cursor: Tab lo acepta y Esc lo descarta.

use std::path::Path;

use eframe::egui::text::{CCursor, CCursorRange, CharIndex};
use eframe::egui::{self, FontId, Id, Key, Modifiers, Pos2, Rect, Ui, pos2, vec2};

use crate::functions::ai::copilot::Suggestion;
use crate::ui::theme::{MUTED, SURFACE, TEXT};

/// Lo que se hizo con la sugerencia.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Answer {
    Accepted,
    Dismissed,
}

#[derive(Default)]
pub struct Ghost {
    pub suggestion: Option<Suggestion>,
    /// Se está pintando en este fotograma.
    pub visible: bool,
    pub answer: Option<Answer>,
}

impl Ghost {
    /// ¿Vale para este archivo tal como está, con el cursor en el byte `cursor`?
    pub fn fits(&self, path: &Path, text: &str, cursor: usize) -> bool {
        self.suggestion
            .as_ref()
            .is_some_and(|s| s.cursor == cursor && s.path == path && s.text == text)
    }

    /// Antes del texto: se queda con Tab y Esc. Devuelve si se aceptó y cambió el texto.
    pub fn before(
        &mut self,
        ui: &mut Ui,
        id: Id,
        path: &Path,
        text: &mut String,
        cursor: usize,
    ) -> bool {
        if !self.fits(path, text, cursor) || !ui.memory(|m| m.has_focus(id)) {
            return false;
        }
        let (accept, dismiss) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Tab),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if !accept && !dismiss {
            return false;
        }
        let Some(suggestion) = self.suggestion.take() else {
            return false;
        };
        if dismiss {
            self.answer = Some(Answer::Dismissed);
            return false;
        }
        self.answer = Some(Answer::Accepted);
        text.replace_range(suggestion.cursor..suggestion.end, &suggestion.insert);
        let after = text[..suggestion.cursor + suggestion.insert.len()]
            .chars()
            .count();
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let cursor = CCursor::new(CharIndex(after));
        state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
        state.store(ui.ctx(), id);
        true
    }

    /// Pinta cómo quedaría el texto al aceptar. `caret` es el hueco del cursor en pantalla y
    /// `left`, donde empiezan las líneas.
    pub fn paint(&mut self, ui: &Ui, caret: Rect, left: f32, font: &FontId) {
        let Some(suggestion) = &self.suggestion else {
            return;
        };
        self.visible = true;
        // Lo que se conserva tras la sugerencia, hasta el final de la línea.
        let rest = suggestion.text[suggestion.end..]
            .lines()
            .next()
            .unwrap_or_default();
        let insert = suggestion.insert.replace('\r', "");
        let count = insert.split('\n').count();
        let painter = ui.painter();
        for (i, line) in insert.split('\n').enumerate() {
            let at: Pos2 = if i == 0 {
                caret.left_top()
            } else {
                pos2(left, caret.top() + caret.height() * i as f32)
            };
            // Tapa lo que haya debajo para que no se mezclen las letras.
            let width = (ui.clip_rect().right() - at.x).max(0.0);
            painter.rect_filled(
                Rect::from_min_size(at, vec2(width, caret.height())),
                0.0,
                SURFACE.get(),
            );
            let ghost = painter.layout_no_wrap(line.to_owned(), font.clone(), MUTED.get());
            let end = at.x + ghost.size().x;
            painter.galley(at, ghost, MUTED.get());
            if i + 1 == count && !rest.is_empty() {
                let kept = painter.layout_no_wrap(rest.to_owned(), font.clone(), TEXT.get());
                painter.galley(pos2(end, at.y), kept, TEXT.get());
            }
        }
    }
}
