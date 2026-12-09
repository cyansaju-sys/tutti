//! La pantalla con el logo que tapa un momento la ventana al cambiar de proyecto, para que se note.

use std::path::Path;

use eframe::egui::{self, Align2, Color32, FontId, Id, Order, Sense, emath::easing, pos2, vec2};

use crate::i18n::t;
use crate::ui::theme::{ACCENT, BG, MUTED, TEXT};
use crate::widgets::layout::welcome;

/// Cuánto dura en total, lo que tarda en entrar cada cosa y lo que tarda en irse (segundos).
const SHOWN: f64 = 1.5;
const ENTER: f64 = 0.45;
const LEAVE: f64 = 0.35;
/// Lo que recorre al entrar, y cuánto va detrás cada cosa de la anterior.
const TRAVEL: f32 = 90.0;
const STAGGER: f64 = 0.1;

pub struct Splash {
    project: String,
    /// Se vuelve atrás: todo se mueve de derecha a izquierda.
    reversed: bool,
    /// Desde el primer fotograma en que se dibuja: lo que tarde en cargar no le quita tiempo.
    since: Option<f64>,
}

impl Splash {
    pub fn new(project: &Path, reversed: bool) -> Self {
        let name = project.file_name().unwrap_or(project.as_os_str());
        Self {
            project: name.to_string_lossy().into_owned(),
            reversed,
            since: None,
        }
    }

    /// La dibuja encima de todo, moviéndose de izquierda a derecha (o al revés): el logo y los textos
    /// entran uno tras otro y al final la pantalla se va por el otro lado. `false` cuando ya terminó.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let now = ctx.input(|i| i.time);
        let passed = now - *self.since.get_or_insert(now);
        if passed >= SHOWN {
            return false;
        }
        let screen = ctx.content_rect();
        let leaving = ((passed - (SHOWN - LEAVE)) / LEAVE).clamp(0.0, 1.0) as f32;
        let side = if self.reversed { -1.0 } else { 1.0 };
        let gone = side * screen.width() * easing::cubic_in(leaving);
        // La entrada de la cosa número `order`: cuánto le falta por recorrer y cuánto se ve.
        let enter = |order: f64| {
            let done = ((passed - order * STAGGER) / ENTER).clamp(0.0, 1.0) as f32;
            let eased = easing::cubic_out(done);
            (gone - side * TRAVEL * (1.0 - eased), eased)
        };
        egui::Area::new(Id::unique("project-splash"))
            .order(Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let cover = screen.translate(vec2(gone, 0.0));
                // Los clics no llegan a lo que sigue tapado.
                ui.allocate_rect(cover.intersect(screen), Sense::click_and_drag());
                ui.painter().rect_filled(cover, 0.0, BG.get());
                let center = screen.center();
                let logo = egui::Rect::from_center_size(center - vec2(0.0, 40.0), vec2(72.0, 72.0));
                let (x, seen) = enter(0.0);
                welcome::logo_image()
                    .tint(ACCENT.get().gamma_multiply(seen))
                    .paint_at(ui, logo.translate(vec2(x, 0.0)));
                let line = |order: f64, below: f32, text: &str, size: f32, color: Color32| {
                    let (x, seen) = enter(order);
                    ui.painter().text(
                        pos2(center.x + x, logo.bottom() + below),
                        Align2::CENTER_CENTER,
                        text,
                        FontId::proportional(size),
                        color.gamma_multiply(seen),
                    );
                };
                line(1.0, 30.0, &self.project, 24.0, TEXT.get());
                line(2.0, 58.0, t("splash.opening"), 12.0, MUTED.get());
            });
        ctx.request_repaint();
        true
    }
}
