//! «Personalizaciones del agente»: las secciones a la izquierda y la elegida a la derecha, con su
//! título y para qué sirve.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align2, FontId, Margin, RichText, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};

use crate::functions::chat::mentions::{self, Group};
use crate::functions::tutti::Section;
use crate::i18n::t;
use crate::ui::dialog::{self, Kind};
use crate::ui::theme::{LINE, MUTED, PANEL, TEXT, overlay};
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

    /// Cuántos hay de cada apartado que es una lista.
    pub fn counts(project: &Path) -> HashMap<Item, usize> {
        [
            (Item::Agents, Group::Roles),
            (Item::Mcp, Group::Mcp),
            (Item::Powers, Group::Powers),
            (Item::Skills, Group::Skills),
            (Item::Hooks, Group::Hooks),
            (Item::Steering, Group::Steering),
            (Item::Specs, Group::Specs),
            (Item::Roadmap, Group::Roadmap),
            (Item::Docs, Group::Docs),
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

/// Cada cuánto se vuelven a contar los apartados mientras el diálogo está abierto.
const RECOUNT: std::time::Duration = std::time::Duration::from_secs(3);
const NAV: f32 = 204.0;
const NAV_ROW: f32 = 28.0;

type Counted = (PathBuf, std::time::Instant, HashMap<Item, usize>);

/// Una fila de la lista de la izquierda: el nombre y, a la derecha, cuántos hay.
fn nav_row(ui: &mut Ui, label: &str, count: Option<usize>, selected: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), NAV_ROW), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 6.0, overlay(16));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, overlay(8));
    }
    let color = if selected || response.hovered() {
        TEXT.get()
    } else {
        MUTED.get()
    };
    let mut right = rect.right() - 10.0;
    if let Some(count) = count.filter(|&n| n > 0) {
        let drawn = ui.painter().text(
            pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            count,
            FontId::proportional(11.0),
            MUTED.get(),
        );
        right = drawn.left() - 6.0;
    }
    let clip = egui::Rect::from_min_max(rect.min, pos2(right, rect.bottom()));
    ui.painter_at(clip).text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        color,
    );
    response
}

/// El diálogo abierto en `item`: una lista de apartados con su número y, al lado, el elegido en un
/// panel.
pub fn show(ctx: &egui::Context, item: &mut Item, project: &Path, mut panels: Panels) -> Shown {
    let screen = ctx.content_rect().size();
    let width = (screen.x - 60.0).min(1040.0);
    let height = (screen.y * 0.76).max(260.0);
    let mut shown = Shown::default();
    let counts_id = egui::Id::unique("customize-counts");
    let mut counted: Option<Counted> = ctx.data(|d| d.get_temp(counts_id));
    if counted
        .as_ref()
        .is_none_or(|(p, at, _)| p != project || at.elapsed() > RECOUNT)
    {
        counted = Some((
            project.to_path_buf(),
            std::time::Instant::now(),
            Item::counts(project),
        ));
        ctx.data_mut(|d| d.insert_temp(counts_id, counted.clone()));
    }
    let counts = counted.map(|(_, _, c)| c).unwrap_or_default();
    let folder = project
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    ctx.request_repaint_after(RECOUNT);
    let (_, dismissed) = dialog::frame(ctx, "customize", width, Margin::same(12), |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let title = RichText::new(t("hub.customizeTitle")).size(13.0).strong();
            ui.label(title.color(TEXT.get()));
            ui.label(RichText::new(folder).size(12.0).color(MUTED.get()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                shown.close = dialog::button(ui, "×", Kind::Ghost, true)
                    .on_hover_text(t("title.close"))
                    .clicked();
            });
        });
        ui.add_space(6.0);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let split = area.left() + NAV;

        let list = egui::Rect::from_min_max(area.min, pos2(split - 8.0, area.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ScrollArea::vertical()
                .id_salt("customize-list")
                .show(ui, |ui| {
                    for one in Item::ALL {
                        // Una línea separa los apartados de siempre de los que se ven menos.
                        if one == Item::Roadmap {
                            ui.add_space(6.0);
                            let (line, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 1.0),
                                Sense::hover(),
                            );
                            ui.painter().hline(
                                line.x_range(),
                                line.center().y,
                                Stroke::new(1.0, LINE.get()),
                            );
                            ui.add_space(6.0);
                        }
                        let count = counts.get(&one).copied();
                        if nav_row(ui, one.label(), count, one == *item).clicked() {
                            *item = one;
                        }
                    }
                });
        });

        // El apartado elegido va en un panel con borde.
        let panel = egui::Rect::from_min_max(pos2(split, area.top()), area.max);
        ui.painter().rect(
            panel,
            10.0,
            PANEL.get(),
            Stroke::new(1.0, LINE.get()),
            egui::StrokeKind::Inside,
        );
        let body = panel.shrink2(vec2(28.0, 22.0));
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
        let title = RichText::new(item.label()).size(21.0).strong();
        ui.label(title.color(TEXT.get()));
        let tip = item
            .section()
            .and_then(Section::add_tip)
            .or_else(|| (item == Item::Powers).then(|| t("powers.add")));
        if let Some(tip) = tip {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                add = dialog::button(ui, &format!("+  {tip}"), Kind::Ghost, true).clicked();
            });
        }
    });
    let description = RichText::new(item.description())
        .size(12.5)
        .color(MUTED.get());
    ui.add(egui::Label::new(description).wrap());
    ui.add_space(14.0);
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
