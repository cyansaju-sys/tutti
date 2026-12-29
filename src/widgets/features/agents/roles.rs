//! La sección «Agentes» al pie del explorador, como en la app anterior: los roles del proyecto,
//! plegable, con lanzarlos, ver su grafo, añadir, editar y borrar.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Image, ImageSource, Rect, ScrollArea, Sense, Ui, pos2, vec2,
};

use super::{AgentsPanel, Event, icon, role_form, role_graph};
use crate::functions::orchestra::plan::{self, Role};
use crate::functions::{editor::files, system::storage};
use crate::i18n::{t, tv};
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::glyphs::chevron;
use crate::ui::splitter;
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, MUTED, OK, TEXT};

/// La misma clave que en la app anterior.
const COLLAPSED_KEY: &str = "tutti.files.rolesCollapsed";
const HEIGHT_KEY: &str = "tutti.files.rolesHeight";
/// Lo que como poco queda del árbol al agrandar los roles.
const LEAST_TREE: f32 = 100.0;
const REFRESH: Duration = Duration::from_secs(5);
const HEADER: f32 = 28.0;
const ROW: f32 = 22.0;
/// Parte del explorador que ocupa abierta.
const SHARE: f32 = 0.3;

macro_rules! menu_icon {
    ($name:literal) => {
        egui::include_image!(concat!("../../../../assets/menu/", $name, ".svg"))
    };
}

/// El alto elegido, sin tapar el árbol ni quedarse sin ver nada.
fn clamp_height(wanted: f32, available: f32) -> f32 {
    wanted.min(available - LEAST_TREE).max(HEADER + ROW * 2.0)
}

#[derive(Default)]
pub struct Section {
    /// Los del proyecto y cuándo se leyeron.
    listed: Option<(PathBuf, Instant)>,
    roles: Vec<Role>,
    collapsed: Option<bool>,
    /// El alto elegido arrastrando.
    height: Option<f32>,
    removing: Option<(PathBuf, Confirm)>,
}

impl Section {
    /// Que se vuelvan a leer ya.
    pub fn changed(&mut self) {
        self.listed = None;
    }

    fn read(&mut self, project: &Path) {
        let fresh = self
            .listed
            .as_ref()
            .is_some_and(|(p, at)| p == project && at.elapsed() < REFRESH);
        if !fresh {
            self.roles = plan::roles(project);
            self.listed = Some((project.to_path_buf(), Instant::now()));
        }
    }

    fn collapsed(&mut self) -> bool {
        *self
            .collapsed
            .get_or_insert_with(|| storage::get(COLLAPSED_KEY).as_deref() == Some("1"))
    }
}

/// Un botón de solo icono; devuelve si se pulsó.
fn button(
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    source: ImageSource<'_>,
    color: Color32,
    tip: &str,
    enabled: bool,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(id), sense);
    let tint = if !enabled {
        color.gamma_multiply(0.4)
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
        if color == MUTED.get() {
            ACCENT.get()
        } else {
            color
        }
    } else {
        color
    };
    Image::new(source)
        .tint(tint)
        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(15.0, 15.0)));
    response.on_hover_text(tip).clicked()
}

fn square(right: f32, y: f32, size: f32) -> Rect {
    Rect::from_center_size(pos2(right - size / 2.0, y), vec2(size, size))
}

impl AgentsPanel {
    /// Lo que ocupa la sección en un explorador de ese alto.
    pub fn roles_height(&mut self, available: f32) -> f32 {
        if self.section.collapsed() {
            return HEADER;
        }
        let chosen = self
            .section
            .height
            .or_else(|| storage::get(HEIGHT_KEY)?.parse().ok());
        match chosen {
            Some(wanted) => clamp_height(wanted, available),
            None => (available * SHARE).max(HEADER + ROW * 2.0),
        }
    }

    /// La raya entre el árbol y los roles, a la altura `y`. Con el árbol o los roles plegados no
    /// hay qué repartir.
    pub fn roles_divider(&mut self, ui: &mut Ui, area: Rect, y: f32, tree_folded: bool) {
        let rect = Rect::from_x_y_ranges(area.x_range(), y - 3.0..=y + 3.0);
        if tree_folded || self.section.collapsed() {
            return splitter::line(ui, rect);
        }
        let response = splitter::handle(ui, rect, Id::unique("roles-split"));
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.section.height = Some(clamp_height(area.bottom() - pointer.y, area.height()));
        }
        if response.drag_stopped()
            && let Some(height) = self.section.height
        {
            storage::set(HEIGHT_KEY, &height.to_string());
        }
        if response.double_clicked() {
            self.section.height = None;
            storage::set(HEIGHT_KEY, "");
        }
    }

    /// `can_run`: está activado el reparto de tareas, que es quien lanza los roles.
    pub fn roles_section(&mut self, ui: &mut Ui, project: &Path, can_run: bool) {
        self.section.read(project);
        let collapsed = self.section.collapsed();
        ui.spacing_mut().item_spacing.y = 0.0;

        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
        let y = row.center().y;
        let mut right = row.right() - 8.0;
        let add = square(right, y, 24.0);
        right = add.left();
        let graph = square(right, y, 24.0);
        right = graph.left();
        let play = square(right, y, 24.0);

        let title = Rect::from_min_max(row.min, pos2(play.left(), row.bottom()));
        let response = ui.interact(title, Id::unique("roles-title"), Sense::click());
        chevron(
            ui.painter(),
            pos2(row.left() + 20.0, y),
            !collapsed,
            MUTED.get(),
        );
        let color = if response.hovered() {
            ACCENT.get()
        } else {
            TEXT.get()
        };
        // Falso negrita, como el nombre del proyecto.
        for shift in [0.0, 0.5] {
            ui.painter().text(
                pos2(row.left() + 30.0 + shift, y),
                Align2::LEFT_CENTER,
                t("fs.roles"),
                FontId::proportional(12.0),
                color,
            );
        }
        if response.clicked() {
            self.section.collapsed = Some(!collapsed);
            storage::set(COLLAPSED_KEY, if collapsed { "0" } else { "1" });
        }

        let runnable = can_run && !self.section.roles.is_empty();
        let tip = t("fs.playRoles");
        if button(
            ui,
            play,
            "play",
            menu_icon!("play"),
            OK.get(),
            tip,
            runnable,
        ) {
            self.goal = Some(String::new());
        }
        let muted = MUTED.get();
        let tip = t("rg.open");
        if button(ui, graph, "graph", menu_icon!("route"), muted, tip, true) {
            let view = role_graph::Graph::new(project);
            self.role_graph = Some((project.to_path_buf(), view));
        }
        let tip = t("fs.addRole");
        if button(ui, add, "add", menu_icon!("add"), muted, tip, true) {
            let form = role_form::Form::new(project, None);
            self.role_form = Some((project.to_path_buf(), form));
        }
        if !collapsed {
            self.role_rows(ui, project);
        }
        self.remove_role_dialog(ui.ctx());
    }

    fn role_rows(&mut self, ui: &mut Ui, project: &Path) {
        let mut open = None;
        let mut edit = None;
        let mut remove = None;
        ScrollArea::vertical()
            .id_salt("roles")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if self.section.roles.is_empty() {
                    let (row, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                    ui.painter().text(
                        pos2(row.left() + 30.0, row.center().y),
                        Align2::LEFT_CENTER,
                        t("fs.rolesEmpty"),
                        FontId::proportional(11.0),
                        MUTED.get(),
                    );
                }
                for role in &self.section.roles {
                    let (full, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    let row = full.shrink2(vec2(4.0, 0.0));
                    let hovered = ui.rect_contains_pointer(row);
                    if hovered {
                        ui.painter().rect_filled(row, 4.0, ACCENT_BG.get());
                    }
                    let y = row.center().y;
                    let logo = Rect::from_center_size(pos2(row.left() + 32.0, y), vec2(15.0, 15.0));
                    if role.agent.is_empty() {
                        Image::new(menu_icon!("robot"))
                            .tint(MUTED.get())
                            .paint_at(ui, logo);
                    } else {
                        icon::paint(ui, logo, &role.agent, &role.agent);
                    }
                    let mut right = row.right() - 4.0;
                    let mut on_button = false;
                    if hovered {
                        let trash = square(right, y, 20.0);
                        let pencil = square(trash.left(), y, 20.0);
                        right = pencil.left();
                        on_button =
                            ui.rect_contains_pointer(trash) || ui.rect_contains_pointer(pencil);
                        let muted = MUTED.get();
                        let id = ("edit", &role.name);
                        let tip = t("fs.editRole");
                        if button(ui, pencil, id, menu_icon!("edit"), muted, tip, true) {
                            edit = Some(role.name.clone());
                        }
                        let id = ("delete", &role.name);
                        let color = if ui.rect_contains_pointer(trash) {
                            DANGER.get()
                        } else {
                            muted
                        };
                        let tip = t("fs.deleteRole");
                        if button(ui, trash, id, menu_icon!("delete"), color, tip, true) {
                            remove = Some(role.name.clone());
                        }
                    }
                    let clip = Rect::from_min_max(row.min, pos2(right, row.bottom()));
                    ui.painter_at(clip).text(
                        pos2(logo.right() + 6.0, y),
                        Align2::LEFT_CENTER,
                        &role.name,
                        FontId::proportional(12.0),
                        TEXT.get(),
                    );
                    let response = if role.depends_on.is_empty() {
                        response
                    } else {
                        response.on_hover_text(format!("← {}", role.depends_on.join(", ")))
                    };
                    if response.clicked() && !on_button {
                        open = Some(role.name.clone());
                    }
                }
            });
        if let Some(name) = open {
            let file = plan::role_file(project, &name);
            self.events.push(Event::OpenFile(file));
        }
        if let Some(name) = edit {
            let form = role_form::Form::new(project, Some(&name));
            self.role_form = Some((project.to_path_buf(), form));
        }
        if let Some(name) = remove {
            let message = tv("fs.confirmDeleteRole", &[("name", &name)]);
            let question = Confirm::new(message, t("fs.deleteRole")).danger();
            self.section.removing = Some((plan::role_file(project, &name), question));
        }
    }

    fn remove_role_dialog(&mut self, ctx: &egui::Context) {
        let Some((file, question)) = &mut self.section.removing else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        if answer == Answer::Accept
            && let Err(e) = files::trash(file)
        {
            self.events.push(Event::Error(e));
        }
        self.section.removing = None;
        self.section.changed();
    }
}
