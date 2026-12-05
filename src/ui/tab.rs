//! El aspecto de todas las pestañas: apoyadas en una línea; la activa, con borde y las esquinas de
//! arriba apenas redondeadas, se une a lo que hay debajo, y entre las demás hay un separador fino.

use eframe::egui::{Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind};

use crate::ui::theme::{overlay, shadow};

/// Alto de una pestaña.
pub const HEIGHT: f32 = 28.0;
/// Alto de la fila que las contiene: el de las pestañas, sin aire encima.
pub const BAR: f32 = HEIGHT;
const RADIUS: u8 = 6;
const EDGE: u8 = 22;

/// Las esquinas de una fila que va arriba de su tarjeta.
pub const CARD_TOP: CornerRadius = CornerRadius {
    nw: 7,
    ne: 7,
    sw: 0,
    se: 0,
};

const TOP: CornerRadius = CornerRadius {
    nw: RADIUS,
    ne: RADIUS,
    sw: 0,
    se: 0,
};

/// La fila, algo más oscura que su contenido, y la línea sobre la que se apoyan; va antes que las
/// pestañas. `corners` son las de la tarjeta que toca.
pub fn bar(painter: &Painter, row: Rect, corners: CornerRadius) {
    painter.rect_filled(row, corners, shadow(36));
    let stroke = Stroke::new(1.0, overlay(EDGE));
    painter.hline(row.x_range(), row.bottom() - 0.5, stroke);
}

/// Las pestañas de una fila, que se pintan de izquierda a derecha.
#[derive(Default)]
pub struct Strip {
    /// Si la anterior era la activa; `None` antes de la primera.
    previous: Option<bool>,
}

impl Strip {
    /// El fondo de la siguiente. `fill` es el color de lo que hay debajo de la fila.
    pub fn paint(
        &mut self,
        painter: &Painter,
        rect: Rect,
        fill: Color32,
        active: bool,
        hovered: bool,
    ) {
        if active {
            painter.rect_filled(rect, TOP, fill);
            let stroke = Stroke::new(1.0, overlay(EDGE));
            painter.rect_stroke(rect, TOP, stroke, StrokeKind::Inside);
            // Sin borde por abajo: se funde con el contenido.
            let inside = rect.left() + 1.0..=rect.right() - 1.0;
            painter.hline(inside, rect.bottom() - 0.5, Stroke::new(1.0, fill));
        } else {
            if hovered {
                painter.rect_filled(rect.with_max_y(rect.bottom() - 1.0), TOP, overlay(9));
            }
            if self.previous == Some(false) {
                let y = rect.center().y;
                let stroke = Stroke::new(1.0, overlay(EDGE));
                painter.vline(rect.left(), y - 7.0..=y + 7.0, stroke);
            }
        }
        self.previous = Some(active);
    }
}

/// El fondo de una fila de una lista vertical (la de terminales).
pub fn list_row(painter: &Painter, rect: Rect, active: bool, hovered: bool) {
    if active || hovered {
        painter.rect_filled(rect, 4.0, overlay(if active { 20 } else { 10 }));
    }
}
