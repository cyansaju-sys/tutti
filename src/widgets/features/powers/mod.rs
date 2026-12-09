//! El apartado «Powers», como en la app anterior: los instalados en el proyecto y los globales, y el
//! diálogo para instalar uno desde una carpeta o crearlo con lo que ya se tiene. Se quitan a la
//! papelera.

mod create;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, FontId, Id, Image, ImageSource, Rect, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

use crate::functions::editor::files;
use crate::functions::orchestra::powers::{self, Power};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Answer, Confirm};
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, LINE, MUTED, TEXT};

const REFRESH: Duration = Duration::from_secs(3);
const ROW: f32 = 44.0;

macro_rules! menu_icon {
    ($name:literal) => {
        egui::include_image!(concat!("../../../../assets/menu/", $name, ".svg"))
    };
}

struct Listed {
    power: Power,
    global: bool,
    contents: String,
}

#[derive(Default)]
pub struct PowersPanel {
    list: Vec<Listed>,
    read: Option<(Option<PathBuf>, Instant)>,
    removing: Option<(PathBuf, String, Confirm)>,
    notices: Vec<(bool, String)>,
    /// El diálogo de añadir; `true`: se eligió crear y falta decir dónde.
    adding: Option<bool>,
    creating: Option<create::Dialog>,
}

/// Lo elegido en el diálogo de añadir.
enum Choice {
    Mine,
    Project,
    Global,
}

/// Una opción del diálogo: icono, nombre y qué hace, a todo lo ancho.
fn option(ui: &mut Ui, source: ImageSource<'_>, name: &str, hint: &str, enabled: bool) -> bool {
    let width = ui.available_width();
    let hint = ui.painter().layout(
        hint.to_owned(),
        FontId::proportional(12.0),
        MUTED.get(),
        width - 52.0,
    );
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, hint.size().y + 34.0), sense);
    let hot = enabled && (response.hovered() || response.has_focus());
    let fade = |color: egui::Color32| {
        if enabled {
            color
        } else {
            color.gamma_multiply(0.5)
        }
    };
    let border = if hot { ACCENT.get() } else { LINE.get() };
    if hot {
        ui.painter().rect_filled(rect, 8.0, ACCENT_BG.get());
    }
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, fade(border)),
        StrokeKind::Inside,
    );
    let icon = Rect::from_center_size(pos2(rect.left() + 21.0, rect.center().y), vec2(18.0, 18.0));
    Image::new(source)
        .tint(fade(ACCENT.get()))
        .paint_at(ui, icon);
    let at = pos2(rect.left() + 40.0, rect.top() + 8.0);
    // Dos veces: falso negrita.
    for shift in [0.0, 0.5] {
        ui.painter().text(
            at + vec2(shift, 0.0),
            Align2::LEFT_TOP,
            name,
            FontId::proportional(12.0),
            fade(TEXT.get()),
        );
    }
    ui.painter()
        .galley(at + vec2(0.0, 18.0), hint, fade(MUTED.get()));
    response.clicked()
}

/// El botón punteado de cuando no hay ninguno.
fn empty_button(ui: &mut Ui) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let hot = response.hovered() || response.has_focus();
    let (line, color) = if hot {
        ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
        (ACCENT.get(), ACCENT.get())
    } else {
        (LINE.get(), MUTED.get())
    };
    let r = rect.shrink(0.5);
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    ui.painter().extend(Shape::dashed_line(
        &corners,
        Stroke::new(1.0, line),
        4.0,
        3.0,
    ));
    let text = ui.painter().layout_no_wrap(
        t("powers.add").to_owned(),
        FontId::proportional(12.0),
        color,
    );
    let left = rect.center().x - (text.size().x + 23.0) / 2.0;
    let icon = Rect::from_center_size(pos2(left + 7.5, rect.center().y), vec2(15.0, 15.0));
    Image::new(menu_icon!("add")).tint(color).paint_at(ui, icon);
    ui.painter().galley(
        pos2(left + 23.0, rect.center().y - text.size().y / 2.0),
        text,
        color,
    );
    response.clicked()
}

impl PowersPanel {
    pub fn take_notices(&mut self) -> Vec<(bool, String)> {
        std::mem::take(&mut self.notices)
    }

    /// El «+» de la cabecera del apartado.
    pub fn add(&mut self) {
        self.adding = Some(false);
    }

    /// Devuelve el archivo que se debe abrir.
    pub fn show(&mut self, ui: &mut Ui, project: Option<&Path>) -> Option<PathBuf> {
        let fresh = self
            .read
            .as_ref()
            .is_some_and(|(p, at)| p.as_deref() == project && at.elapsed() < REFRESH);
        if !fresh {
            self.list = powers::installed(project)
                .into_iter()
                .map(|(power, global)| Listed {
                    contents: powers::contents(&power),
                    power,
                    global,
                })
                .collect();
            self.read = Some((project.map(Path::to_path_buf), Instant::now()));
        }
        let mut opened = None;
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ScrollArea::vertical()
                    .id_salt("powers")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if self.list.is_empty() && empty_button(ui) {
                            self.adding = Some(false);
                        }
                        opened = self.rows(ui);
                    });
            });
        self.add_dialog(ui.ctx(), project);
        self.confirm(ui.ctx());
        self.create(ui.ctx(), project);
        opened
    }

    fn rows(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let mut opened = None;
        let mut remove = None;
        for item in &self.list {
            let power = &item.power;
            let (row, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let hovered = ui.rect_contains_pointer(row);
            if hovered {
                ui.painter().rect_filled(row, 8.0, ACCENT_BG.get());
            }
            let icon =
                Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(15.0, 15.0));
            let source = if item.global {
                menu_icon!("public")
            } else {
                menu_icon!("folder_open")
            };
            Image::new(source).tint(ACCENT.get()).paint_at(ui, icon);
            let trash =
                Rect::from_center_size(pos2(row.right() - 16.0, row.center().y), vec2(24.0, 24.0));
            let right = if hovered {
                trash.left()
            } else {
                row.right() - 4.0
            };
            let painter = ui.painter_at(Rect::from_min_max(row.min, pos2(right, row.bottom())));
            let x = row.left() + 34.0;
            for shift in [0.0, 0.5] {
                painter.text(
                    pos2(x + shift, row.top() + 14.0),
                    Align2::LEFT_CENTER,
                    &power.name,
                    FontId::proportional(12.0),
                    TEXT.get(),
                );
            }
            let scope = t(if item.global {
                "powers.global"
            } else {
                "powers.project"
            });
            let detail = if item.contents.is_empty() {
                scope.to_owned()
            } else {
                format!("{scope} · {}", item.contents)
            };
            painter.text(
                pos2(x, row.top() + 31.0),
                Align2::LEFT_CENTER,
                detail,
                FontId::proportional(11.0),
                MUTED.get(),
            );
            let mut on_trash = false;
            if hovered {
                let id = Id::unique(("power-remove", &power.dir));
                let button = ui.interact(trash, id, Sense::click());
                on_trash = button.hovered();
                let color = if on_trash {
                    ui.painter()
                        .rect_filled(trash, 6.0, DANGER.get().gamma_multiply(0.15));
                    DANGER.get()
                } else {
                    MUTED.get()
                };
                Image::new(menu_icon!("delete"))
                    .tint(color)
                    .paint_at(ui, Rect::from_center_size(trash.center(), vec2(16.0, 16.0)));
                if button.on_hover_text(t("powers.remove")).clicked() {
                    remove = Some((power.dir.clone(), power.name.clone()));
                }
            }
            let response = if power.description.is_empty() || on_trash {
                response
            } else {
                response.on_hover_text(&power.description)
            };
            if response.clicked() && !on_trash {
                opened = powers::main_file(power);
            }
        }
        if let Some((dir, name)) = remove {
            let message = tv("powers.removeText", &[("name", &name)]);
            let question = Confirm::new(message, t("powers.remove"))
                .title(t("powers.removeTitle"))
                .danger();
            self.removing = Some((dir, name, question));
        }
        opened
    }

    fn add_dialog(&mut self, ctx: &egui::Context, project: Option<&Path>) {
        let Some(mine) = self.adding else {
            return;
        };
        let (title, hint) = if mine {
            (t("powers.createTitle"), t("powers.createHint"))
        } else {
            (t("powers.addTitle"), t("powers.addHint"))
        };
        let mut choice = None;
        let closed = dialog::show(ctx, "power-add", 400.0, Some(title), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            dialog::text(ui, hint);
            if !mine {
                let source = menu_icon!("auto_awesome");
                let (name, hint) = (t("powers.fromMine"), t("powers.fromMineHint"));
                if option(ui, source, name, hint, true) {
                    choice = Some(Choice::Mine);
                }
            }
            let hint = if project.is_some() {
                t("powers.projectHint")
            } else {
                t("powers.needProject")
            };
            let source = menu_icon!("folder_open");
            if option(ui, source, t("powers.project"), hint, project.is_some()) {
                choice = Some(Choice::Project);
            }
            let source = menu_icon!("public");
            let (name, hint) = (t("powers.global"), t("powers.globalHint"));
            if option(ui, source, name, hint, true) {
                choice = Some(Choice::Global);
            }
        });
        match choice {
            Some(Choice::Mine) => self.adding = Some(true),
            Some(choice) => {
                self.adding = None;
                let global = matches!(choice, Choice::Global);
                if mine {
                    self.creating = Some(create::Dialog::new(project, global));
                } else {
                    self.install(project.filter(|_| !global));
                }
            }
            None if closed => self.adding = None,
            None => {}
        }
    }

    fn create(&mut self, ctx: &egui::Context, project: Option<&Path>) {
        let Some(dialog) = &mut self.creating else {
            return;
        };
        match dialog.show(ctx, project) {
            create::Outcome::Open => {}
            create::Outcome::Closed => self.creating = None,
            create::Outcome::Created(name) => {
                self.notices
                    .push((false, tv("powers.created", &[("name", &name)])));
                self.creating = None;
                self.read = None;
            }
            create::Outcome::Failed(e) => self.notices.push((true, e)),
        }
    }

    fn install(&mut self, project: Option<&Path>) {
        let Some(source) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        match powers::install(project, &source) {
            Ok(_) => self.notices.push((false, t("powers.installed").to_owned())),
            Err(e) => self.notices.push((true, e)),
        }
        self.read = None;
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let Some((dir, name, question)) = &mut self.removing else {
            return;
        };
        match question.show(ctx) {
            Some(Answer::Accept) => {
                match files::trash(dir) {
                    Ok(()) => self
                        .notices
                        .push((false, tv("powers.removed", &[("name", name)]))),
                    Err(e) => self.notices.push((true, e)),
                }
                self.removing = None;
                self.read = None;
            }
            Some(_) => self.removing = None,
            None => {}
        }
    }
}
