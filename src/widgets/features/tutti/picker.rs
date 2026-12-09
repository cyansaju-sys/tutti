//! A qué agente se le piden las cosas: la píldora con el elegido, que despliega los instalados.

use eframe::egui::{
    self, FontId, Popup, Rect, RectAlign, Role, Sense, Stroke, StrokeKind, Ui, UiKind, WidgetInfo,
    pos2, vec2,
};

use crate::functions::ai::agents::Agent;
use crate::functions::tutti::ask;
use crate::i18n::t;
use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, ACCENT_BG, LINE, MUTED, TEXT};
use crate::widgets::features::agents::icon;
use crate::widgets::layout::menu;

/// `Menu` con `width={260}`, menos su relleno y su borde.
const MENU_WIDTH: f32 = 246.0;
const ICON: f32 = 14.0;

#[derive(Default)]
pub struct Picker {
    list: Vec<Agent>,
    /// El comando del elegido a mano; sin elegir, el preferido.
    chosen: Option<String>,
}

impl Picker {
    /// Los instalados ahora.
    pub fn set_list(&mut self, list: Vec<Agent>) {
        self.list = list;
    }

    /// A quién se le pide: el elegido o, si no está, el preferido.
    pub fn current(&self) -> Option<&Agent> {
        self.list
            .iter()
            .find(|a| Some(&a.command) == self.chosen.as_ref())
            .or_else(|| ask::preferred(&self.list))
    }

    /// La píldora; sin ningún agente, dice por qué.
    pub fn show(&mut self, ui: &mut Ui) {
        let Some(agent) = self.current().cloned() else {
            let text = egui::RichText::new(t("sf.noAgent")).size(11.0);
            ui.label(text.color(MUTED.get()));
            return;
        };
        let galley =
            ui.painter()
                .layout_no_wrap(agent.name.clone(), FontId::proportional(12.0), TEXT.get());
        // Icono delante y flecha detrás.
        let size = vec2(galley.size().x + 52.0, galley.size().y + 10.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &agent.name));
        let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        let hot = open || response.hovered() || response.has_focus();
        if hot {
            ui.painter().rect_filled(rect, 8.0, ACCENT_BG.get());
        }
        let border = if hot { ACCENT.get() } else { LINE.get() };
        ui.painter()
            .rect_stroke(rect, 8.0, Stroke::new(1.0, border), StrokeKind::Inside);
        let y = rect.center().y;
        let logo = Rect::from_center_size(pos2(rect.left() + 16.0, y), vec2(ICON, ICON));
        icon::paint(ui, logo, &agent.name, &agent.command);
        let at = pos2(rect.left() + 28.0, y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, TEXT.get());
        chevron(
            ui.painter(),
            pos2(rect.right() - 12.0, y),
            true,
            MUTED.get(),
        );

        Popup::menu(&response)
            .align(RectAlign::BOTTOM_END)
            .gap(4.0)
            .info(egui::UiStackInfo::new(UiKind::Menu))
            .show(|ui| {
                ui.set_width(MENU_WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                for a in &self.list {
                    let checked = a.command == agent.command;
                    if menu::checked_item(ui, &a.name, t("as.willOpen"), checked).clicked() {
                        self.chosen = Some(a.command.clone());
                    }
                }
            });
    }
}

#[cfg(test)]
#[path = "../../../../tests/widgets/features/tutti/picker.rs"]
mod tests;
