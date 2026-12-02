use eframe::egui::{self, Image, ImageSource, Rect, Sense, Ui, vec2};

use crate::ui::theme::{ACCENT_BG, LINE};

const BAR_WIDTH: f32 = 48.0;
const BUTTON: f32 = 36.0;
const ICON: f32 = 24.0;

/// Apartados de la barra lateral, en el orden de la app anterior.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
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

    /// Título de la sección (el `tt.*` de la app anterior).
    pub fn title(self) -> &'static str {
        match self {
            Tab::Files => "Explorador",
            Tab::Tutti => "Tutti",
            Tab::Agents => "Agentes",
            Tab::Search => "Buscar",
            Tab::Git => "Git",
            Tab::Powers => "Powers",
            Tab::Ai => "Consumo de IA",
        }
    }

    /// Texto al pasar el ratón (el `tab.*` de la app anterior).
    fn tooltip(self) -> &'static str {
        match self {
            Tab::Files => "Archivos",
            Tab::Tutti => "Specs, hooks, steering y skills",
            Tab::Agents => "Agentes",
            Tab::Search => "Buscar",
            Tab::Git => "Git",
            Tab::Powers => "Powers",
            Tab::Ai => "Consumo e historial de IA",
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

/// Estado de la barra lateral: qué apartado está elegido y si su sección está abierta.
pub struct Sidebar {
    pub tab: Tab,
    pub open: bool,
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            tab: Tab::default(),
            open: true,
        }
    }
}

impl Sidebar {
    /// Columna de iconos. Pulsar el del apartado abierto cierra la sección.
    pub fn bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        if self.open {
            ui.painter().vline(
                rect.right() - 0.5,
                rect.y_range(),
                egui::Stroke::new(1.0, LINE),
            );
        }
        ui.add_space(2.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        for tab in Tab::ALL {
            let selected = self.tab == tab && self.open;
            let (slot, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), BUTTON), Sense::click());
            let button = Rect::from_center_size(slot.center(), vec2(BUTTON, BUTTON));
            if selected || response.hovered() {
                ui.painter().rect_filled(button, 6.0, ACCENT_BG);
            }
            let icon = Rect::from_center_size(button.center(), vec2(ICON, ICON));
            Image::new(tab.icon()).paint_at(ui, icon);
            if response.on_hover_text(tab.tooltip()).clicked() {
                if selected {
                    self.open = false;
                } else {
                    self.tab = tab;
                    self.open = true;
                }
            }
        }
    }

    pub const fn bar_width() -> f32 {
        BAR_WIDTH
    }
}
