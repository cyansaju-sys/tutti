//! «Personalizaciones del agente»: las secciones a la izquierda y la elegida a la derecha, con su
//! título y para qué sirve.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, ImageSource, Margin, RichText, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};

use super::sessions::row;
use crate::functions::chat::mentions::{self, Group};
use crate::functions::tutti::Section;
use crate::i18n::t;
use crate::ui::dialog::{self, Kind};
use crate::ui::theme::{LINE, MUTED, TEXT};
use crate::widgets::features::agents::AgentsPanel;
use crate::widgets::features::powers::PowersPanel;
use crate::widgets::features::tutti::TuttiView;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Item {
    Agents,
    AgentsMd,
    Mcp,
    Powers,
    Skills,
    Hooks,
    Steering,
    Specs,
    Roadmap,
    Docs,
}

/// Las que se ven en la columna; el resto está en «Ver más».
pub const PINNED: [Item; 6] = [
    Item::Agents,
    Item::Mcp,
    Item::Skills,
    Item::Hooks,
    Item::Steering,
    Item::Specs,
];

impl Item {
    pub const ALL: [Item; 10] = [
        Item::Agents,
        Item::AgentsMd,
        Item::Mcp,
        Item::Powers,
        Item::Skills,
        Item::Hooks,
        Item::Steering,
        Item::Specs,
        Item::Roadmap,
        Item::Docs,
    ];

    pub fn label(self) -> &'static str {
        t(match self {
            Item::Agents => "tab.agents",
            Item::AgentsMd => "tutti.agentsTitle",
            Item::Mcp => "tutti.mcp",
            Item::Powers => "tab.powers",
            Item::Skills => "tutti.skills",
            Item::Hooks => "tutti.hooks",
            Item::Steering => "tutti.steering",
            Item::Specs => "tutti.specs",
            Item::Roadmap => "tutti.roadmap",
            Item::Docs => "tutti.docs",
        })
    }

    fn description(self) -> &'static str {
        t(match self {
            Item::Agents => "hub.desc.agents",
            Item::AgentsMd => "hub.desc.agentsmd",
            Item::Mcp => "hub.desc.mcp",
            Item::Powers => "hub.desc.powers",
            Item::Skills => "hub.desc.skills",
            Item::Hooks => "hub.desc.hooks",
            Item::Steering => "hub.desc.steering",
            Item::Specs => "hub.desc.specs",
            Item::Roadmap => "hub.desc.roadmap",
            Item::Docs => "hub.desc.docs",
        })
    }

    pub fn icon(self) -> ImageSource<'static> {
        match self {
            Item::Agents => egui::include_image!("../../../../assets/menu/smart_toy.svg"),
            Item::Mcp => egui::include_image!("../../../../assets/menu/dns.svg"),
            Item::Skills => egui::include_image!("../../../../assets/menu/lightbulb.svg"),
            Item::Hooks => egui::include_image!("../../../../assets/menu/webhook.svg"),
            Item::Steering => egui::include_image!("../../../../assets/menu/explore.svg"),
            Item::Specs => egui::include_image!("../../../../assets/menu/checklist.svg"),
            _ => egui::include_image!("../../../../assets/menu/description.svg"),
        }
    }

    /// La sección de Tutti que es; los roles y los Powers no lo son.
    fn section(self) -> Option<Section> {
        match self {
            Item::Agents | Item::Powers => None,
            Item::AgentsMd => Some(Section::Agents),
            Item::Mcp => Some(Section::Mcp),
            Item::Skills => Some(Section::Skills),
            Item::Hooks => Some(Section::Hooks),
            Item::Steering => Some(Section::Steering),
            Item::Specs => Some(Section::Specs),
            Item::Roadmap => Some(Section::Roadmap),
            Item::Docs => Some(Section::Docs),
        }
    }

    /// Cuántos hay de cada uno de los de la columna.
    pub fn counts(project: &Path) -> HashMap<Item, usize> {
        [
            (Item::Agents, Group::Roles),
            (Item::Mcp, Group::Mcp),
            (Item::Skills, Group::Skills),
            (Item::Hooks, Group::Hooks),
            (Item::Steering, Group::Steering),
            (Item::Specs, Group::Specs),
        ]
        .into_iter()
        .map(|(item, group)| (item, mentions::items(project, group).len()))
        .collect()
    }
}

/// Los paneles que se enseñan dentro.
pub struct Panels<'a> {
    pub tutti: &'a mut TuttiView,
    pub powers: &'a mut PowersPanel,
    pub agents: &'a mut AgentsPanel,
    /// Se pueden lanzar los roles.
    pub can_run: bool,
}

#[derive(Default)]
pub struct Shown {
    pub close: bool,
    /// Un archivo que abrir en el editor (se cierra el diálogo).
    pub open: Option<PathBuf>,
}

/// El diálogo abierto en `item`.
pub fn show(ctx: &egui::Context, item: &mut Item, project: &Path, mut panels: Panels) -> Shown {
    let screen = ctx.content_rect().size();
    let width = (screen.x - 60.0).min(900.0);
    let height = (screen.y * 0.7).max(240.0);
    let mut shown = Shown::default();
    let (_, dismissed) = dialog::frame(ctx, "customize", width, Margin::same(12), |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let title = RichText::new(t("hub.customizeTitle")).size(13.0);
            ui.label(title.color(TEXT.get()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                shown.close = dialog::button(ui, "×", Kind::Ghost, true)
                    .on_hover_text(t("title.close"))
                    .clicked();
            });
        });
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let split = area.left() + 190.0;
        let line = Stroke::new(1.0, LINE.get());
        ui.painter().hline(area.x_range(), area.top(), line);
        ui.painter().vline(split, area.y_range(), line);

        let list =
            egui::Rect::from_min_max(area.min + vec2(0.0, 8.0), pos2(split - 8.0, area.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ScrollArea::vertical()
                .id_salt("customize-list")
                .show(ui, |ui| {
                    for one in Item::ALL {
                        if row(ui, one.icon(), one.label(), None, one == *item).clicked() {
                            *item = one;
                        }
                    }
                });
        });

        let body = egui::Rect::from_min_max(pos2(split + 20.0, area.top() + 14.0), area.max);
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.push_id(("customize", *item), |ui| {
                section(ui, *item, project, &mut panels, &mut shown);
            });
        });
    });
    shown.close |= dismissed || shown.open.is_some();
    shown
}

fn section(ui: &mut Ui, item: Item, project: &Path, panels: &mut Panels, shown: &mut Shown) {
    let mut add = false;
    ui.horizontal(|ui| {
        let title = RichText::new(item.label()).size(18.0).strong();
        ui.label(title.color(TEXT.get()));
        let tip = item
            .section()
            .and_then(Section::add_tip)
            .or_else(|| (item == Item::Powers).then(|| t("powers.add")));
        if let Some(tip) = tip {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                add = dialog::button(ui, "+", Kind::Ghost, true)
                    .on_hover_text(tip)
                    .clicked();
            });
        }
    });
    let description = RichText::new(item.description())
        .size(12.0)
        .color(MUTED.get());
    ui.add(egui::Label::new(description).wrap());
    ui.add_space(10.0);
    match item.section() {
        Some(section) => {
            panels.tutti.set_project(Some(project));
            if add {
                panels.tutti.add(section, &mut shown.open);
            }
            let opened = panels.tutti.only(ui, section);
            shown.open = shown.open.take().or(opened);
            // El formulario de creación es una pestaña del editor: el diálogo estorba.
            shown.close |= panels.tutti.form_title().is_some();
        }
        None if item == Item::Powers => {
            if add {
                panels.powers.add();
            }
            let opened = panels.powers.show(ui, Some(project));
            shown.open = shown.open.take().or(opened);
        }
        None => {
            ScrollArea::vertical()
                .id_salt("customize-roles")
                .show(ui, |ui| {
                    panels.agents.roles_section(ui, project, panels.can_run);
                });
        }
    }
}
