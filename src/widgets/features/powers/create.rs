//! El diálogo de crear un Power eligiendo qué MCP, steering, skills y hooks se copian en él.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui::{
    self, Align2, FontId, Pos2, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};

use crate::functions::orchestra::power_create::{self, Draft, Sources};
use crate::i18n::t;
use crate::ui::dialog::{self, Kind};
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, MUTED, TEXT};

pub struct Dialog {
    sources: Sources,
    draft: Draft,
    global: bool,
    /// Recién abierto: el foco va al nombre.
    fresh: bool,
}

pub enum Outcome {
    Open,
    Closed,
    /// Con el nombre del Power.
    Created(String),
    /// Se queda abierto para corregirlo.
    Failed(String),
}

/// La casilla, en acento al marcarla (el tema deja las de egui sin fondo).
fn check_box(ui: &Ui, center: Pos2, on: bool) {
    let rect = Rect::from_center_size(center, vec2(13.0, 13.0));
    if on {
        ui.painter().rect_filled(rect, 3.0, ACCENT.get());
        egui::Image::new(egui::include_image!("../../../../assets/menu/check.svg"))
            .tint(BG.get())
            .paint_at(ui, rect.shrink(1.0));
    } else {
        ui.painter()
            .rect_stroke(rect, 3.0, Stroke::new(1.0, MUTED.get()), StrokeKind::Inside);
    }
}

/// Una fila marcable: casilla, nombre y, a la derecha, de dónde sale. Devuelve si se pulsó.
fn row(ui: &mut Ui, on: bool, label: &str, hint: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, label));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
    }
    let y = rect.center().y;
    check_box(ui, pos2(rect.left() + 13.0, y), on);
    let mut right = rect.right() - 6.0;
    if !hint.is_empty() {
        let drawn = ui.painter().text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(11.0),
            MUTED.get(),
        );
        right = drawn.left() - 8.0;
    }
    let clip = Rect::from_min_max(rect.min, pos2(right, rect.bottom()));
    ui.painter_at(clip).text(
        pos2(rect.left() + 28.0, y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        TEXT.get(),
    );
    response.clicked()
}

fn heading(ui: &mut Ui, text: &str, size: f32, color: egui::Color32) {
    ui.label(RichText::new(text).size(size).strong().color(color));
}

/// Un grupo con su título; cada elemento es (id, nombre, de dónde sale).
fn group(
    ui: &mut Ui,
    title: &str,
    items: &[(String, String, String)],
    picked: &mut BTreeSet<String>,
) {
    if items.is_empty() {
        return;
    }
    heading(ui, title, 11.0, MUTED.get());
    for (id, label, hint) in items {
        if row(ui, picked.contains(id), label, hint) && !picked.remove(id) {
            picked.insert(id.clone());
        }
    }
    ui.add_space(6.0);
}

/// La casilla de incluir los valores, con su aviso debajo.
fn values_option(ui: &mut Ui, on: &mut bool) {
    let width = ui.available_width();
    let text = |text: &str, size, color| {
        let font = FontId::proportional(size);
        ui.painter()
            .layout(text.to_owned(), font, color, width - 24.0)
    };
    let label = text(t("powers.withValues"), 12.0, TEXT.get());
    let hint = text(t("powers.withValuesHint"), 11.0, MUTED.get());
    let height = label.size().y + hint.size().y + 2.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response
        .widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, t("powers.withValues")));
    if response.clicked() {
        *on = !*on;
    }
    check_box(ui, pos2(rect.left() + 7.0, rect.top() + 8.0), *on);
    let at = pos2(rect.left() + 24.0, rect.top());
    let below = at + vec2(0.0, label.size().y + 2.0);
    ui.painter().galley(at, label, TEXT.get());
    ui.painter().galley(below, hint, MUTED.get());
}

fn field(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    let frame = input::slim_frame()
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 5));
    ui.add(input::single(value, hint).frame(frame))
}

fn same(names: &[String]) -> Vec<(String, String, String)> {
    names
        .iter()
        .map(|n| (n.clone(), n.clone(), String::new()))
        .collect()
}

impl Dialog {
    /// `global`: dónde se crea, elegido en el diálogo anterior.
    pub fn new(project: Option<&Path>, global: bool) -> Self {
        Self {
            sources: power_create::sources(project),
            draft: Draft::default(),
            global,
            fresh: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, project: Option<&Path>) -> Outcome {
        let Self {
            sources,
            draft,
            global,
            fresh,
        } = self;
        let mcp: Vec<(String, String, String)> = sources
            .mcp
            .iter()
            .map(|(name, agents)| {
                let agents: Vec<&str> = agents.iter().map(|a| a.name()).collect();
                (name.clone(), name.clone(), agents.join(", "))
            })
            .collect();
        let steering: Vec<(String, String, String)> = sources
            .steering
            .iter()
            .map(|(id, name)| {
                let scope = if id.starts_with("global:") {
                    t("powers.global")
                } else {
                    t("powers.project")
                };
                (id.clone(), name.clone(), scope.to_owned())
            })
            .collect();
        let mut outcome = Outcome::Open;
        let first = std::mem::take(fresh);
        let closed = dialog::show(
            ctx,
            "power-create",
            460.0,
            Some(t("powers.createTitle")),
            |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                let name = field(ui, &mut draft.name, t("powers.name"));
                if first {
                    name.request_focus();
                }
                field(ui, &mut draft.description, t("powers.description"));
                field(ui, &mut draft.keywords, t("powers.keywords"));
                heading(ui, t("powers.include"), 12.0, TEXT.get());
                ScrollArea::vertical()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .max_height(224.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let nothing = mcp.is_empty()
                            && steering.is_empty()
                            && sources.skills.is_empty()
                            && sources.hooks.is_empty();
                        if nothing {
                            dialog::text(ui, t("powers.noneToInclude"));
                        }
                        group(ui, t("powers.secMcp"), &mcp, &mut draft.mcp);
                        group(ui, t("powers.secSteering"), &steering, &mut draft.steering);
                        let skills = same(&sources.skills);
                        group(ui, t("powers.secSkills"), &skills, &mut draft.skills);
                        let hooks = same(&sources.hooks);
                        group(ui, t("powers.secHooks"), &hooks, &mut draft.hooks);
                    });
                if !draft.mcp.is_empty() {
                    values_option(ui, &mut draft.with_values);
                }
                dialog::actions(ui, |ui| {
                    let ready = draft.ready();
                    if dialog::button(ui, t("powers.create"), Kind::Primary, ready).clicked() {
                        outcome = match power_create::create(project, *global, draft) {
                            Ok(_) => Outcome::Created(draft.name.trim().to_owned()),
                            Err(e) => Outcome::Failed(e),
                        };
                    }
                    if dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked() {
                        outcome = Outcome::Closed;
                    }
                });
            },
        );
        if first {
            ctx.request_repaint();
        }
        match outcome {
            Outcome::Open if closed => Outcome::Closed,
            other => other,
        }
    }
}
