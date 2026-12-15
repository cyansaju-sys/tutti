use eframe::egui::{
    self, CursorIcon, Image, ImageSource, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2,
    vec2,
};

use crate::functions::system::storage;
use crate::i18n::t;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, MUTED, TEXT};
use crate::widgets::layout::menu;

const BAR_WIDTH: f32 = 52.0;
const BUTTON: f32 = 36.0;
const ICON: f32 = 20.0;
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
            Tab::Files => egui::include_image!("../../../../assets/sidebar/files.svg"),
            Tab::Tutti => egui::include_image!("../../../../assets/sidebar/tutti.svg"),
            Tab::Agents => egui::include_image!("../../../../assets/sidebar/agents.svg"),
            Tab::Search => egui::include_image!("../../../../assets/sidebar/search.svg"),
            Tab::Git => egui::include_image!("../../../../assets/sidebar/git.svg"),
            Tab::Powers => egui::include_image!("../../../../assets/sidebar/mcp.svg"),
            Tab::Ai => egui::include_image!("../../../../assets/sidebar/ai.svg"),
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
    /// Archivos con cambios, para el número sobre el icono de git.
    pub git_changes: usize,
}

/// El globo con un número en la esquina de un icono; a partir de 100 pone «99+».
fn badge(ui: &Ui, center: egui::Pos2, count: usize) {
    let text = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };
    let font = egui::FontId::proportional(9.5);
    let galley = ui.painter().layout_no_wrap(text, font, BG.get());
    let size = vec2((galley.size().x + 8.0).max(15.0), 15.0);
    let rect = Rect::from_center_size(center, size);
    ui.painter().rect_filled(rect, 7.5, ACCENT.get());
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, BG.get());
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
            git_changes: 0,
        }
    }
}

impl Sidebar {
    /// Columna de iconos. Pulsar el del apartado abierto cierra la sección; arrastrar uno lo
    /// cambia de sitio. `bottom` dibuja lo que va pegado abajo (el engranaje).
    pub fn bar(&mut self, ui: &mut Ui, bottom: impl FnOnce(&mut Ui)) {
        let rect = ui.max_rect();
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 6.0;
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
            // El elegido va relleno de acento; los demás, apagados.
            if selected {
                ui.painter()
                    .rect_filled(button, 12.0, ACCENT.get().gamma_multiply(dim));
            } else if response.hovered() {
                ui.painter()
                    .rect_filled(button, 12.0, ACCENT_BG.get().gamma_multiply(dim));
            }
            let tint = if selected {
                BG.get()
            } else if response.hovered() {
                TEXT.get()
            } else {
                MUTED.get()
            };
            let icon = Rect::from_center_size(button.center(), vec2(ICON, ICON));
            Image::new(tab.icon())
                .tint(tint.gamma_multiply(dim))
                .paint_at(ui, icon);
            if tab == Tab::Git && self.git_changes > 0 {
                badge(ui, button.right_top() + vec2(-3.0, 5.0), self.git_changes);
            }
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
                12.0,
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

    /// En «Modo agentes» no hay columna de iconos: pestañas Archivos y Cambios (más el apartado
    /// abierto) y un «+» para los demás. Tutti y Powers están en «Personalización».
    pub fn hub_tabs(&mut self, ui: &mut Ui) {
        let mut shown = vec![Tab::Files, Tab::Git];
        if !shown.contains(&self.tab) {
            shown.push(self.tab);
        }
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            for &tab in &shown {
                let selected = self.tab == tab;
                let color = if selected { TEXT.get() } else { MUTED.get() };
                let image = Image::new(tab.icon())
                    .tint(color)
                    .fit_to_exact_size(vec2(14.0, 14.0));
                let label = match tab {
                    Tab::Files => t("hub.files"),
                    Tab::Git => t("hub.changes"),
                    other => other.title(),
                };
                let label = egui::RichText::new(label).size(12.0).color(color);
                let button = egui::Button::image_and_text(image, label)
                    .fill(if selected {
                        ACCENT_BG.get()
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .corner_radius(6.0);
                let response = ui.add(button);
                if tab == Tab::Git && self.git_changes > 0 {
                    badge(
                        ui,
                        response.rect.right_top() + vec2(-2.0, 2.0),
                        self.git_changes,
                    );
                }
                if response.clicked() {
                    self.tab = tab;
                }
            }
            let more = ui
                .add(egui::Button::new(egui::RichText::new("+").color(MUTED.get())).frame(false))
                .on_hover_text(t("hub.more"));
            egui::Popup::menu(&more).show(|ui| {
                ui.set_width(200.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let hidden = [Tab::Tutti, Tab::Powers];
                for tab in self.order.clone() {
                    if !shown.contains(&tab)
                        && !hidden.contains(&tab)
                        && menu::icon_item(ui, tab.icon(), tab.title()).clicked()
                    {
                        self.tab = tab;
                    }
                }
            });
        });
    }

    pub const fn bar_width() -> f32 {
        BAR_WIDTH
    }
}

#[cfg(test)]
#[path = "../../../../tests/widgets/layout/sidebar/mod.rs"]
mod tests;
