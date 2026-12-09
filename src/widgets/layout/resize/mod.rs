use eframe::egui::{CursorIcon, Id, Rect, ResizeDirection, Sense, Ui, ViewportCommand, pos2, vec2};

const EDGE: f32 = 5.0;
const CORNER: f32 = 10.0;

/// Zonas en los bordes y esquinas para cambiar el tamaño de la ventana sin marco nativo.
/// Se llama al final, para que queden por encima del resto de la interfaz.
pub fn handles(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if ctx.input(|i| {
        i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
    }) {
        return;
    }
    let r = ctx.content_rect();
    let (l, t, rt, b) = (r.left(), r.top(), r.right(), r.bottom());
    let zones = [
        // Esquinas primero: ganan a los bordes donde se solapan.
        (
            ResizeDirection::NorthWest,
            Rect::from_min_size(pos2(l, t), vec2(CORNER, CORNER)),
            CursorIcon::ResizeNwSe,
        ),
        (
            ResizeDirection::NorthEast,
            Rect::from_min_size(pos2(rt - CORNER, t), vec2(CORNER, CORNER)),
            CursorIcon::ResizeNeSw,
        ),
        (
            ResizeDirection::SouthWest,
            Rect::from_min_size(pos2(l, b - CORNER), vec2(CORNER, CORNER)),
            CursorIcon::ResizeNeSw,
        ),
        (
            ResizeDirection::SouthEast,
            Rect::from_min_size(pos2(rt - CORNER, b - CORNER), vec2(CORNER, CORNER)),
            CursorIcon::ResizeNwSe,
        ),
        (
            ResizeDirection::North,
            Rect::from_min_max(pos2(l + CORNER, t), pos2(rt - CORNER, t + EDGE)),
            CursorIcon::ResizeVertical,
        ),
        (
            ResizeDirection::South,
            Rect::from_min_max(pos2(l + CORNER, b - EDGE), pos2(rt - CORNER, b)),
            CursorIcon::ResizeVertical,
        ),
        (
            ResizeDirection::West,
            Rect::from_min_max(pos2(l, t + CORNER), pos2(l + EDGE, b - CORNER)),
            CursorIcon::ResizeHorizontal,
        ),
        (
            ResizeDirection::East,
            Rect::from_min_max(pos2(rt - EDGE, t + CORNER), pos2(rt, b - CORNER)),
            CursorIcon::ResizeHorizontal,
        ),
    ];
    for (dir, rect, cursor) in zones {
        let response = ui.interact(
            rect,
            Id::unique(("window-resize", dir as u8)),
            Sense::click_and_drag(),
        );
        if response.hovered() || response.dragged() {
            ctx.set_cursor_icon(cursor);
        }
        if response.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}
