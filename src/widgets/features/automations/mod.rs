//! «Automatizaciones»: las tareas que Tutti lanza solas con un agente. Una pestaña más del editor con
//! la lista, el formulario para crear o editar una y las plantillas de partida.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

use crate::functions::automation::{self, Automation, DAYS, Schedule};
use crate::functions::chat::conversation::AGENTS;
use crate::i18n::t;
use crate::ui::dialog::{self, Kind};
use crate::ui::glyphs::chevron;
use crate::ui::input;
use crate::ui::theme::{LINE, MUTED, PANEL, TEXT, overlay};
use crate::widgets::layout::menu;

const REFRESH: Duration = Duration::from_secs(3);
const MAX_WIDTH: f32 = 940.0;

/// Lo que la vista pide a la aplicación.
pub enum Event {
    /// Lanzarla ahora, en una sesión nueva.
    Run(Automation),
    /// Abrir una sesión con ese agente (su ejecutable) y este texto, para crear una conversando.
    AskAgent(String, String),
    /// Un aviso para el pie (el `bool` dice si es un error).
    Notice(bool, String),
}

/// El formulario abierto: la automatización y los campos del horario, que se juntan al guardar.
struct Draft {
    auto: Automation,
    /// 0 a mano, 1 cada día, 2 cada semana.
    kind: usize,
    day: u32,
    hour: u32,
    minute: u32,
}

impl Draft {
    fn new(auto: Automation) -> Self {
        let (kind, day, hour, minute) = match auto.schedule {
            Schedule::Manual => (0, 0, 9, 0),
            Schedule::Daily { hour, minute } => (1, 0, hour, minute),
            Schedule::Weekly { day, hour, minute } => (2, day, hour, minute),
        };
        Self {
            auto,
            kind,
            day,
            hour,
            minute,
        }
    }

    fn schedule(&self) -> Schedule {
        let (hour, minute) = (self.hour, self.minute);
        match self.kind {
            0 => Schedule::Manual,
            1 => Schedule::Daily { hour, minute },
            _ => Schedule::Weekly {
                day: self.day,
                hour,
                minute,
            },
        }
    }
}

#[derive(Default)]
pub struct AutomationsPanel {
    project: Option<PathBuf>,
    list: Vec<Automation>,
    loaded: Option<Instant>,
    draft: Option<Draft>,
    /// Las plantillas están plegadas.
    templates_folded: bool,
    /// El agente con el que se crea conversando.
    creator: String,
    events: Vec<Event>,
}

impl AutomationsPanel {
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn reload(&mut self) {
        self.list = self
            .project
            .as_deref()
            .map(automation::list)
            .unwrap_or_default();
        self.loaded = Some(Instant::now());
    }

    fn notice(&mut self, error: bool, text: impl Into<String>) {
        self.events.push(Event::Notice(error, text.into()));
    }

    /// Importa los `.automation.md` que se soltaron en la ventana.
    fn dropped(&mut self, ctx: &egui::Context, project: &Path) {
        let files: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for file in files {
            match automation::import(project, &file) {
                Ok(_) => self.notice(false, t("auto.imported")),
                Err(e) => self.notice(true, e),
            }
            self.reload();
        }
    }

    fn import_dialog(&mut self, project: &Path) {
        let Some(file) = rfd::FileDialog::new()
            .add_filter("automation", &["md"])
            .pick_file()
        else {
            return;
        };
        match automation::import(project, &file) {
            Ok(_) => self.notice(false, t("auto.imported")),
            Err(e) => self.notice(true, e),
        }
        self.reload();
    }

    pub fn show(&mut self, ui: &mut Ui, project: &Path) {
        if self.project.as_deref() != Some(project) {
            self.project = Some(project.to_path_buf());
            self.draft = None;
            self.reload();
        } else if self.loaded.is_none_or(|at| at.elapsed() > REFRESH) {
            self.reload();
        }
        ui.ctx().request_repaint_after(REFRESH);
        self.dropped(&ui.ctx().clone(), project);
        ScrollArea::vertical()
            .id_salt("automations")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ui.available_width().min(MAX_WIDTH);
                let side = ((ui.available_width() - width) / 2.0).max(16.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(width - 2.0 * 16.0_f32.min(side));
                        ui.spacing_mut().item_spacing.y = 8.0;
                        self.header(ui, project);
                        ui.add_space(4.0);
                        ui.painter().hline(
                            ui.max_rect().x_range(),
                            ui.cursor().top(),
                            (1.0, LINE.get()),
                        );
                        ui.add_space(8.0);
                        if self.draft.is_some() {
                            self.form(ui, project);
                        } else if self.list.is_empty() {
                            self.empty(ui, project);
                        } else {
                            self.cards(ui, project);
                        }
                        ui.add_space(20.0);
                        self.templates(ui);
                    });
                });
            });
    }

    fn header(&mut self, ui: &mut Ui, project: &Path) {
        ui.add_space(12.0);
        let mut import = false;
        let mut create = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let title = RichText::new(t("auto.title")).size(13.0).strong();
                ui.label(title.color(TEXT.get()));
                let sub = RichText::new(t("auto.subtitle"))
                    .size(11.5)
                    .color(MUTED.get());
                ui.add(egui::Label::new(sub).wrap());
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let more = dialog::button(ui, "⋯", Kind::Ghost, true).on_hover_text(t("auto.more"));
                egui::Popup::menu(&more)
                    .align(egui::RectAlign::BOTTOM_END)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                    .show(|ui| {
                        ui.set_width(180.0);
                        import = menu::item(ui, t("auto.import"), None, true).clicked();
                        if menu::item(ui, t("auto.reload"), None, true).clicked() {
                            self.reload();
                        }
                    });
                create = dialog::button(ui, t("auto.create"), Kind::Ghost, true).clicked();
            });
        });
        if create {
            self.draft = Some(Draft::new(Automation::new(&default_agent())));
        }
        if import {
            self.import_dialog(project);
        }
    }

    fn empty(&mut self, ui: &mut Ui, project: &Path) {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            let title = RichText::new(t("auto.emptyTitle")).size(13.0).strong();
            ui.label(title.color(TEXT.get()));
            let body = RichText::new(t("auto.emptyBody"))
                .size(12.0)
                .color(MUTED.get());
            ui.add(egui::Label::new(body).wrap());
            ui.add_space(6.0);
            if self.creator.is_empty() {
                self.creator = default_agent();
            }
            // Con qué agente se crea y se lanzará la conversación.
            ui.horizontal(|ui| {
                let width = 240.0;
                ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                let current = AGENTS
                    .iter()
                    .find(|a| a.command() == self.creator)
                    .map_or(self.creator.as_str(), |a| a.name());
                egui::ComboBox::from_id_salt("auto-creator")
                    .selected_text(current)
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for agent in AGENTS {
                            ui.selectable_value(
                                &mut self.creator,
                                agent.command().to_owned(),
                                agent.name(),
                            );
                        }
                    });
                if dialog::button(ui, t("auto.createAgent"), Kind::Primary, true).clicked() {
                    self.events.push(Event::AskAgent(
                        self.creator.clone(),
                        automation::ask_to_create(project),
                    ));
                }
            });
            ui.add_space(4.0);
            let drop = RichText::new(t("auto.drop")).size(10.5).color(MUTED.get());
            ui.label(drop);
        });
        ui.add_space(36.0);
    }

    fn cards(&mut self, ui: &mut Ui, project: &Path) {
        let mut run = None;
        let mut edit = None;
        let mut remove = None;
        let mut toggle = None;
        for (at, auto) in self.list.iter().enumerate() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        let name = RichText::new(&auto.name).size(12.5).strong();
                        ui.label(name.color(TEXT.get()));
                        let agent = AGENTS
                            .iter()
                            .find(|a| a.command() == auto.agent)
                            .map_or(auto.agent.as_str(), |a| a.name());
                        let info = format!("{} · {agent}", auto.schedule.label());
                        ui.label(RichText::new(info).size(11.0).color(MUTED.get()));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if dialog::button(ui, t("auto.delete"), Kind::Danger, true).clicked() {
                            remove = Some(at);
                        }
                        if dialog::button(ui, t("auto.edit"), Kind::Ghost, true).clicked() {
                            edit = Some(at);
                        }
                        if dialog::button(ui, t("auto.run"), Kind::Ghost, true).clicked() {
                            run = Some(at);
                        }
                        let mut on = auto.enabled;
                        if ui.checkbox(&mut on, t("auto.enabled")).changed() {
                            toggle = Some((at, on));
                        }
                    });
                });
            });
        }
        if let Some(at) = run {
            let auto = self.list[at].clone();
            automation::mark_run(project, &auto.id, automation::now());
            self.events.push(Event::Run(auto));
        }
        if let Some(at) = edit {
            self.draft = Some(Draft::new(self.list[at].clone()));
        }
        if let Some((at, on)) = toggle {
            let mut auto = self.list[at].clone();
            auto.enabled = on;
            if let Err(e) = automation::save(project, &auto) {
                self.notice(true, e);
            }
            self.reload();
        }
        if let Some(at) = remove {
            if let Err(e) = automation::delete(project, &self.list[at].id) {
                self.notice(true, e);
            }
            self.reload();
        }
    }

    fn form(&mut self, ui: &mut Ui, project: &Path) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let (mut save, mut cancel) = (false, false);
        card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            label(ui, t("auto.name"));
            ui.add(input::single(&mut draft.auto.name, "").desired_width(f32::INFINITY));
            label(ui, t("auto.agent"));
            let current = AGENTS
                .iter()
                .find(|a| a.command() == draft.auto.agent)
                .map_or(draft.auto.agent.as_str(), |a| a.name());
            egui::ComboBox::from_id_salt("auto-agent")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for agent in AGENTS {
                        ui.selectable_value(
                            &mut draft.auto.agent,
                            agent.command().to_owned(),
                            agent.name(),
                        );
                    }
                });
            label(ui, t("auto.when"));
            ui.horizontal(|ui| {
                let kinds = [
                    t("auto.kindManual"),
                    t("auto.kindDaily"),
                    t("auto.kindWeekly"),
                ];
                egui::ComboBox::from_id_salt("auto-kind")
                    .selected_text(kinds[draft.kind])
                    .show_ui(ui, |ui| {
                        for (n, text) in kinds.iter().enumerate() {
                            ui.selectable_value(&mut draft.kind, n, *text);
                        }
                    });
                if draft.kind == 2 {
                    egui::ComboBox::from_id_salt("auto-day")
                        .selected_text(t(&format!("auto.dayShort.{}", DAYS[draft.day as usize])))
                        .show_ui(ui, |ui| {
                            for (n, day) in DAYS.iter().enumerate() {
                                let text = t(&format!("auto.dayShort.{day}"));
                                ui.selectable_value(&mut draft.day, n as u32, text);
                            }
                        });
                }
                if draft.kind > 0 {
                    ui.add(
                        egui::DragValue::new(&mut draft.hour)
                            .range(0..=23)
                            .suffix(" h"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut draft.minute)
                            .range(0..=59)
                            .suffix(" min"),
                    );
                }
            });
            label(ui, t("auto.task"));
            let edit = TextEdit::multiline(&mut draft.auto.prompt)
                .desired_rows(7)
                .desired_width(f32::INFINITY);
            ui.add(input::styled(edit, ""));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                save = dialog::button(ui, t("auto.save"), Kind::Primary, true).clicked();
                cancel = dialog::button(ui, t("auto.cancel"), Kind::Ghost, true).clicked();
            });
        });
        if cancel {
            self.draft = None;
        } else if save {
            let schedule = draft.schedule();
            draft.auto.schedule = schedule;
            match automation::save(project, &draft.auto) {
                Ok(_) => {
                    self.draft = None;
                    self.reload();
                }
                Err(e) => self.notice(true, e),
            }
        }
    }

    fn templates(&mut self, ui: &mut Ui) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
        let y = rect.center().y;
        chevron(
            ui.painter(),
            pos2(rect.left() + 8.0, y),
            !self.templates_folded,
            MUTED.get(),
        );
        let title = ui.painter().text(
            pos2(rect.left() + 22.0, y),
            Align2::LEFT_CENTER,
            t("auto.templates"),
            FontId::proportional(12.0),
            TEXT.get(),
        );
        ui.painter().text(
            pos2(title.right() + 8.0, y),
            Align2::LEFT_CENTER,
            3,
            FontId::proportional(11.0),
            MUTED.get(),
        );
        if response.clicked() {
            self.templates_folded = !self.templates_folded;
        }
        if self.templates_folded {
            return;
        }
        let hint = RichText::new(t("auto.templatesHint"))
            .size(11.5)
            .color(MUTED.get());
        ui.label(hint);
        ui.add_space(4.0);
        let gap = 12.0;
        let cell = ((ui.available_width() - 2.0 * gap) / 3.0).max(120.0);
        let mut chosen = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (at, template) in automation::templates(&default_agent()).iter().enumerate() {
                if template_card(ui, cell, template).clicked() {
                    chosen = Some(at);
                }
            }
        });
        if let Some(at) = chosen {
            let template = automation::templates(&default_agent()).remove(at);
            self.draft = Some(Draft::new(template.automation));
        }
    }
}

/// El agente con el que se empieza: el último que se usó en el chat.
fn default_agent() -> String {
    crate::functions::chat::Agent::default()
        .command()
        .to_owned()
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).color(MUTED.get()));
}

/// Un recuadro con borde, del ancho de la columna.
fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(PANEL.get())
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Una plantilla: el nombre y «Plantilla», lo que hace y cuándo corre.
fn template_card(ui: &mut Ui, width: f32, template: &automation::Template) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 112.0), Sense::click());
    let fill = if response.hovered() {
        overlay(10)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        8.0,
        fill,
        Stroke::new(1.0, LINE.get()),
        StrokeKind::Inside,
    );
    let tag = painter.text(
        pos2(rect.right() - 12.0, rect.top() + 18.0),
        Align2::RIGHT_CENTER,
        t("auto.template"),
        FontId::proportional(10.5),
        MUTED.get(),
    );
    let name = painter.layout_no_wrap(
        template.name.clone(),
        FontId::proportional(12.0),
        TEXT.get(),
    );
    let clip = egui::Rect::from_min_max(rect.min, pos2(tag.left() - 8.0, rect.bottom()));
    painter.with_clip_rect(clip).galley(
        pos2(rect.left() + 12.0, rect.top() + 10.0),
        name,
        TEXT.get(),
    );
    let body = painter.layout(
        template.description.clone(),
        FontId::proportional(11.5),
        MUTED.get(),
        width - 24.0,
    );
    painter
        .with_clip_rect(egui::Rect::from_min_max(
            pos2(rect.left(), rect.top() + 34.0),
            pos2(rect.right(), rect.bottom() - 28.0),
        ))
        .galley(
            pos2(rect.left() + 12.0, rect.top() + 36.0),
            body,
            MUTED.get(),
        );
    painter.text(
        pos2(rect.left() + 12.0, rect.bottom() - 14.0),
        Align2::LEFT_CENTER,
        template.automation.schedule.label(),
        FontId::proportional(11.0),
        MUTED.get().gamma_multiply(0.85),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
