//! El apartado «Powers»: los instalados en el proyecto y los globales; se abren, se instalan desde
//! una carpeta, se crean con lo que ya se tiene y se quitan (a la papelera).

mod create;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, ScrollArea, Ui};

use crate::functions::files;
use crate::functions::orchestra::powers::{self, Power};
use crate::i18n::{t, tv};
use crate::ui::dialog::{Answer, Confirm};
use crate::ui::theme::{ACCENT, MUTED, TEXT};

const REFRESH: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct PowersPanel {
    list: Vec<(Power, bool)>,
    read: Option<(Option<PathBuf>, Instant)>,
    removing: Option<(PathBuf, String, Confirm)>,
    notices: Vec<(bool, String)>,
    creating: Option<create::Dialog>,
}

impl PowersPanel {
    pub fn take_notices(&mut self) -> Vec<(bool, String)> {
        std::mem::take(&mut self.notices)
    }

    /// Devuelve el archivo que se debe abrir.
    pub fn show(&mut self, ui: &mut Ui, project: Option<&Path>) -> Option<PathBuf> {
        let fresh = self
            .read
            .as_ref()
            .is_some_and(|(p, at)| p.as_deref() == project && at.elapsed() < REFRESH);
        if !fresh {
            self.list = powers::installed(project);
            self.read = Some((project.map(Path::to_path_buf), Instant::now()));
        }
        let mut opened = None;
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(14, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(
                    RichText::new(t("powers.addHint"))
                        .size(11.0)
                        .color(MUTED.get()),
                );
                ui.horizontal_wrapped(|ui| {
                    let here = ui
                        .add_enabled(project.is_some(), egui::Button::new(t("powers.project")))
                        .on_hover_text(t("powers.projectHint"))
                        .on_disabled_hover_text(t("powers.needProject"));
                    if here.clicked() {
                        self.install(project);
                    }
                    let everywhere = ui
                        .button(t("powers.global"))
                        .on_hover_text(t("powers.globalHint"));
                    if everywhere.clicked() {
                        self.install(None);
                    }
                });
                let mine = ui
                    .button(t("powers.fromMine"))
                    .on_hover_text(t("powers.fromMineHint"));
                if mine.clicked() {
                    self.creating = Some(create::Dialog::new(project));
                }
                ScrollArea::vertical()
                    .id_salt("powers")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (power, global) in &self.list {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let name = RichText::new(&power.name).size(13.0).color(TEXT.get());
                                if ui.add(egui::Button::new(name).frame(false)).clicked() {
                                    opened = powers::main_file(power);
                                }
                                if *global {
                                    let tag = RichText::new(t("powers.global")).size(10.0);
                                    ui.label(tag.color(ACCENT.get()));
                                }
                                let remove = RichText::new("×").size(14.0).color(MUTED.get());
                                if ui
                                    .add(egui::Button::new(remove).frame(false))
                                    .on_hover_text(t("powers.remove"))
                                    .clicked()
                                {
                                    let question = Confirm::new(
                                        tv("powers.removeText", &[("name", &power.name)]),
                                        t("powers.remove"),
                                    )
                                    .title(t("powers.removeTitle"))
                                    .danger();
                                    self.removing =
                                        Some((power.dir.clone(), power.name.clone(), question));
                                }
                            });
                            if !power.description.is_empty() {
                                let text = RichText::new(&power.description).size(11.0);
                                ui.label(text.color(MUTED.get()));
                            }
                        }
                    });
            });
        self.confirm(ui.ctx());
        self.create(ui.ctx(), project);
        opened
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
