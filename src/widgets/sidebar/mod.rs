use eframe::egui::{
    self, Color32, CursorIcon, Image, ImageSource, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    pos2, vec2,
};

use crate::functions::storage;
use crate::i18n::t;
use crate::ui::theme;
use crate::ui::theme::{ACCENT, ACCENT_BG, LINE};

const BAR_WIDTH: f32 = 40.0;
const BUTTON: f32 = 32.0;
const ICON: f32 = 24.0;
/// Ajuste donde se guarda el orden de los iconos (el mismo que usaba la app anterior).
const ORDER_KEY: &str = "sidebar_order";

/// Apartados de la barra lateral, en el orden de la app anterior.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    Files,
    Tutti,
    Agents,
    Search,
    Git,
    Powers,
    Ai,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Files,
        Tab::Tutti,
        Tab::Agents,
        Tab::Search,
        Tab::Git,
        Tab::Powers,
        Tab::Ai,
    ];

    /// Nombre con el que se guarda en los ajustes.
    fn id(self) -> &'static str {
        match self {
            Tab::Files => "files",
            Tab::Tutti => "tutti",
            Tab::Agents => "agents",
            Tab::Search => "search",
            Tab::Git => "git",
            Tab::Powers => "powers",
            Tab::Ai => "ai",
        }
    }

    /// Título de la sección (el `tt.*` de la app anterior).
    pub fn title(self) -> &'static str {
        match self {
            Tab::Files => t("tt.files"),
            Tab::Tutti => t("tt.tutti"),
            Tab::Agents => t("tt.agents"),
            Tab::Search => t("tt.search"),
            Tab::Git => t("tt.git"),
            Tab::Powers => t("tt.powers"),
            Tab::Ai => t("tt.ai"),
        }
    }

    /// Texto al pasar el ratón (el `tab.*` de la app anterior).
    fn tooltip(self) -> &'static str {
        match self {
            Tab::Files => t("tab.files"),
            Tab::Tutti => t("tab.tutti"),
            Tab::Agents => t("tab.agents"),
            Tab::Search => t("tab.search"),
            Tab::Git => t("tab.git"),
            Tab::Powers => t("tab.powers"),
            Tab::Ai => t("tab.ai"),
        }
    }

    fn icon(self) -> ImageSource<'static> {
        match self {
            Tab::Files => egui::include_image!("../../../assets/sidebar/files.svg"),
            Tab::Tutti => egui::include_image!("../../../assets/sidebar/tutti.svg"),
            Tab::Agents => egui::include_image!("../../../assets/sidebar/agents.svg"),
            Tab::Search => egui::include_image!("../../../assets/sidebar/search.svg"),
            Tab::Git => egui::include_image!("../../../assets/sidebar/git.svg"),
            Tab::Powers => egui::include_image!("../../../assets/sidebar/mcp.svg"),
            Tab::Ai => egui::include_image!("../../../assets/sidebar/ai.svg"),
        }
    }
}

/// Las pestañas en el orden guardado; las que no aparezcan en él (p. ej. una nueva) van al final
/// en su orden de siempre.
fn ordered(ids: &[String]) -> Vec<Tab> {
    let mut tabs: Vec<Tab> = Vec::with_capacity(Tab::ALL.len());
    let saved = ids
        .iter()
        .filter_map(|id| Tab::ALL.into_iter().find(|t| t.id() == id));
    for tab in saved.chain(Tab::ALL) {
        if !tabs.contains(&tab) {
            tabs.push(tab);
        }
    }
    tabs
}

/// Pone `dragged` en el lugar de `target`: queda detrás si venía de arriba y delante si venía de abajo.
fn move_to(tabs: &mut Vec<Tab>, dragged: Tab, target: Tab) {
    let position = |tabs: &[Tab], tab| tabs.iter().position(|&t| t == tab);
    let (Some(from), Some(to)) = (position(tabs, dragged), position(tabs, target)) else {
        return;
    };
    tabs.remove(from);
    tabs.insert(to, dragged);
}

/// Estado de la barra lateral: qué apartado está elegido y si su sección está abierta.
pub struct Sidebar {
    pub tab: Tab,
    pub open: bool,
    /// Los iconos, en el orden que haya dejado el usuario.
    order: Vec<Tab>,
    /// El icono que se está arrastrando.
    dragged: Option<Tab>,
}

impl Default for Sidebar {
    fn default() -> Self {
        let saved: Vec<String> = storage::setting(ORDER_KEY)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        Self {
            tab: Tab::default(),
            open: true,
            order: ordered(&saved),
            dragged: None,
        }
    }
}

impl Sidebar {
    /// Columna de iconos. Pulsar el del apartado abierto cierra la sección; arrastrar uno lo
    /// cambia de sitio. `bottom` dibuja lo que va pegado abajo (el engranaje).
    pub fn bar(&mut self, ui: &mut Ui, right: bool, bottom: impl FnOnce(&mut Ui)) {
        let rect = ui.max_rect();
        if self.open {
            // La línea va del lado de la sección.
            let x = if right {
                rect.left() + 0.5
            } else {
                rect.right() - 0.5
            };
            ui.painter()
                .vline(x, rect.y_range(), egui::Stroke::new(1.0, LINE.get()));
        }
        ui.add_space(2.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut buttons = Vec::with_capacity(self.order.len());
        let mut dropped = false;
        for tab in self.order.clone() {
            let selected = self.tab == tab && self.open;
            let (slot, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), BUTTON), Sense::click_and_drag());
            let button = Rect::from_center_size(slot.center(), vec2(BUTTON, BUTTON));
            buttons.push((tab, button));
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.dragged = Some(tab);
            }
            dropped |= response.drag_stopped();
            let dim = if self.dragged == Some(tab) { 0.4 } else { 1.0 };
            if selected || response.hovered() {
                ui.painter()
                    .rect_filled(button, 6.0, ACCENT_BG.get().gamma_multiply(dim));
            }
            let icon = Rect::from_center_size(button.center(), vec2(ICON, ICON));
            Image::new(tab.icon())
                .tint(if theme::is_light() {
                    // Los iconos son claros: en el tema claro se oscurecen.
                    Color32::from_gray(128).gamma_multiply(dim)
                } else {
                    Color32::WHITE.gamma_multiply(dim)
                })
                .paint_at(ui, icon);
            // Mientras se arrastra, sin globos de ayuda que tapen el destino.
            let response = if self.dragged.is_none() {
                response.on_hover_text(tab.tooltip())
            } else {
                response
            };
            if response.clicked() {
                if selected {
                    self.open = false;
                } else {
                    self.tab = tab;
                    self.open = true;
                }
            }
        }
        self.drag(ui, &buttons, dropped);
        let space = Rect::from_min_max(pos2(rect.left(), rect.bottom() - BUTTON - 2.0), rect.max);
        ui.scope_builder(UiBuilder::new().max_rect(space), bottom);
    }

    /// Marca el icono sobre el que se soltaría el arrastrado y, al soltarlo, lo mueve y lo guarda.
    fn drag(&mut self, ui: &mut Ui, buttons: &[(Tab, Rect)], dropped: bool) {
        let Some(dragged) = self.dragged else {
            return;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let over = buttons
            .iter()
            .find(|(tab, rect)| *tab != dragged && pointer.is_some_and(|p| rect.contains(p)));
        if let Some(&(target, rect)) = over {
            ui.painter().rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0, ACCENT.get()),
                StrokeKind::Inside,
            );
            if dropped {
                move_to(&mut self.order, dragged, target);
                let ids: Vec<&str> = self.order.iter().map(|t| t.id()).collect();
                // Las pruebas no tocan los ajustes del usuario.
                if cfg!(not(test)) {
                    storage::set_setting(ORDER_KEY, ids.into());
                }
                ui.ctx().request_repaint();
            }
        }
        // `primary_down` cubre que el botón se suelte sin que llegue `drag_stopped`.
        if dropped || !ui.input(|i| i.pointer.primary_down()) {
            self.dragged = None;
        }
    }

    pub const fn bar_width() -> f32 {
        BAR_WIDTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput};

    #[test]
    fn saved_order_ignores_unknown_ids_and_appends_missing_tabs() {
        let ids = ["git", "nada", "files", "git"].map(String::from);
        let tabs: Vec<&str> = ordered(&ids).iter().map(|t| t.id()).collect();
        assert_eq!(
            tabs,
            ["git", "files", "tutti", "agents", "search", "powers", "ai"]
        );
    }

    #[test]
    fn dragging_an_icon_moves_it_without_selecting_it() {
        let ctx = egui::Context::default();
        let mut sidebar = Sidebar {
            tab: Tab::Files,
            open: true,
            order: Tab::ALL.to_vec(),
            dragged: None,
        };
        let mut frame = |events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(BAR_WIDTH, 400.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| sidebar.bar(ui, false, |_| {}));
            output.textures_delta.clear();
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // Del primer icono al tercero (cada uno ocupa 32 px, sin hueco).
        let (from, to) = (pos2(20.0, 18.0), pos2(20.0, 82.0));
        frame(Vec::new());
        frame(vec![Event::PointerMoved(from)]);
        frame(vec![press(from, true)]);
        frame(vec![Event::PointerMoved(to)]);
        frame(vec![press(to, false)]);
        frame(Vec::new());
        assert_eq!(sidebar.order[..3], [Tab::Tutti, Tab::Agents, Tab::Files]);
        assert!(sidebar.dragged.is_none());
        assert!(sidebar.tab == Tab::Files && sidebar.open);
    }
}
