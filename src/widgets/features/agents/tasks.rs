//! Las tareas que un agente delegó a otros: a quién, con qué modelo, cuánto lleva y cómo acabó.

use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Rect, Sense, Stroke, TextFormat, Ui, pos2, text::LayoutJob,
    vec2,
};

use super::Event;
use crate::functions::orchestra::{Status, TaskInfo, View};
use crate::i18n::{t, tv};
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, LINE, MUTED, OK, TEXT};

const SHOWN: usize = 5;

#[derive(Default)]
pub struct Tasks {
    all: bool,
    expanded: Option<u64>,
}

fn active(status: Status) -> bool {
    matches!(status, Status::Working | Status::NeedsInput)
}

/// Rótulo y color de un estado.
fn look(status: Status) -> (&'static str, Color32) {
    match status {
        Status::Working => ("ag.working", ACCENT.get()),
        Status::NeedsInput => ("ag.needsInput", ACCENT.get()),
        Status::Done => ("ag.done", OK.get()),
        Status::Blocked => ("ag.blocked", ACCENT.get()),
        Status::Failed => ("ag.failed", DANGER.get()),
        Status::Closed => ("ag.closed", MUTED.get()),
    }
}

/// Con segundos mientras es corta.
fn span(time: Duration) -> String {
    match time.as_secs() {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// Texto que envuelve; sin desplegar, dos líneas como mucho.
fn paragraph(ui: &mut Ui, text: &str, size: f32, color: Color32, whole: bool) {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat::simple(FontId::proportional(size), color),
    );
    job.wrap.max_width = ui.available_width();
    if !whole {
        job.wrap.max_rows = 2;
    }
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley, color);
}

impl Tasks {
    pub fn show(&mut self, ui: &mut Ui, view: &View, events: &mut Vec<Event>) {
        if view.tasks.is_empty() {
            return;
        }
        ui.add_space(10.0);
        self.header(ui, &view.tasks, events);
        let shown = if self.all { view.tasks.len() } else { SHOWN };
        for task in view.tasks.iter().take(shown) {
            // Se puede ir a su panel mientras siga abierto.
            let open = view.marks.contains_key(&task.agent_id);
            self.card(ui, task, open, events);
        }
        if view.tasks.len() > SHOWN {
            let text = if self.all {
                t("ag.less").to_owned()
            } else {
                tv("ag.all", &[("n", &view.tasks.len().to_string())])
            };
            let (full, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
            let rect = full.shrink2(vec2(6.0, 0.0));
            let color = if response.hovered() {
                ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
                ACCENT.get()
            } else {
                MUTED.get()
            };
            ui.painter().text(
                pos2(rect.left() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(11.0),
                color,
            );
            if response.clicked() {
                self.all = !self.all;
            }
        }
        // Las duraciones de las que siguen en marcha avanzan solas.
        if view.tasks.iter().any(|t| active(t.status)) {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }

    /// Rótulo, cuántas siguen en curso y el botón para quitar las terminadas.
    fn header(&self, ui: &mut Ui, tasks: &[TaskInfo], events: &mut Vec<Event>) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        ui.painter().hline(
            rect.x_range(),
            rect.top() + 0.5,
            Stroke::new(1.0, LINE.get()),
        );
        let y = rect.center().y + 2.0;
        let title = ui.painter().text(
            pos2(rect.left() + 14.0, y),
            Align2::LEFT_CENTER,
            t("ag.delegated").to_uppercase(),
            FontId::proportional(10.0),
            MUTED.get(),
        );
        let running = tasks.iter().filter(|t| active(t.status)).count();
        if running > 0 {
            let galley = ui.painter().layout_no_wrap(
                tv("ag.running", &[("n", &running.to_string())]),
                FontId::proportional(9.0),
                ACCENT.get(),
            );
            let pill = Rect::from_min_size(
                pos2(title.right() + 6.0, y - 7.0),
                vec2(galley.size().x + 12.0, 14.0),
            );
            ui.painter()
                .rect_filled(pill, 7.0, ACCENT.get().gamma_multiply(0.15));
            ui.painter()
                .galley(pill.center() - galley.size() / 2.0, galley, ACCENT.get());
        }
        if tasks.iter().all(|t| active(t.status)) {
            return;
        }
        let button = Rect::from_center_size(pos2(rect.right() - 18.0, y), vec2(22.0, 22.0));
        let response = ui.interact(button, Id::unique("tasks-clear"), Sense::click());
        let color = if response.hovered() {
            ui.painter().rect_filled(button, 6.0, ACCENT_BG.get());
            ACCENT.get()
        } else {
            MUTED.get()
        };
        egui::Image::new(egui::include_image!("../../../../assets/menu/delete.svg"))
            .tint(color)
            .paint_at(
                ui,
                Rect::from_center_size(button.center(), vec2(14.0, 14.0)),
            );
        if response.on_hover_text(t("ag.clearDone")).clicked() {
            events.push(Event::ClearTasks);
        }
    }

    fn card(&mut self, ui: &mut Ui, task: &TaskInfo, open: bool, events: &mut Vec<Event>) {
        let whole = self.expanded == Some(task.id);
        let (label, color) = look(task.status);
        let background = ui.painter().add(egui::Shape::Noop);
        let mut go = false;
        let frame = egui::Frame::NONE.inner_margin(egui::Margin {
            left: 18,
            right: 12,
            top: 6,
            bottom: 6,
        });
        let inner = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let y = row.center().y;
            let mut x = row.left();
            if active(task.status) {
                ui.painter().circle_filled(pos2(x + 4.0, y), 3.5, color);
                x += 12.0;
            }
            let state = ui.painter().text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                t(label),
                FontId::proportional(10.0),
                color,
            );
            let mut right = row.right();
            if open {
                let button = Rect::from_center_size(pos2(right - 8.0, y), vec2(16.0, 16.0));
                let b = ui.interact(button, Id::unique(("task-go", task.id)), Sense::click());
                let tint = if b.hovered() {
                    ACCENT.get()
                } else {
                    MUTED.get()
                };
                ui.painter().text(
                    button.center(),
                    Align2::CENTER_CENTER,
                    "↗",
                    FontId::proportional(12.0),
                    tint,
                );
                go = b.on_hover_text(t("ag.goTo")).clicked();
                right = button.left() - 4.0;
            }
            let elapsed = task
                .ended
                .map_or_else(|| task.started.elapsed(), |end| end - task.started);
            let time = ui.painter().text(
                pos2(right, y),
                Align2::RIGHT_CENTER,
                span(elapsed),
                FontId::proportional(10.0),
                MUTED.get(),
            );
            let name = Rect::from_min_max(
                pos2(state.right() + 8.0, row.top()),
                pos2((time.left() - 6.0).max(state.right() + 8.0), row.bottom()),
            );
            ui.painter_at(name).text(
                name.left_center(),
                Align2::LEFT_CENTER,
                &task.agent,
                FontId::proportional(12.0),
                TEXT.get(),
            );
            paragraph(ui, &task.task, 11.0, MUTED.get(), whole);
            if let Some(question) = &task.question {
                let text = format!("{}: {question}", t("ag.question"));
                paragraph(ui, &text, 11.0, ACCENT.get(), whole);
            }
            if let Some(summary) = &task.summary {
                let mut text = format!("{}: {summary}", t("ag.summary"));
                if whole && !task.files.is_empty() {
                    text = format!("{text}\n{}", task.files.join("\n"));
                }
                paragraph(ui, &text, 11.0, color, whole);
            }
            let mut foot = tv("ag.from", &[("caller", &task.caller)]);
            for extra in [task.model.as_deref(), task.difficulty]
                .into_iter()
                .flatten()
            {
                foot = format!("{foot} · {extra}");
            }
            paragraph(ui, &foot, 10.0, MUTED.get().gamma_multiply(0.8), false);
        });
        let rect = inner.response.rect.shrink2(vec2(6.0, 1.0));
        let response = ui.interact(rect, Id::unique(("task", task.id)), Sense::click());
        if ui.rect_contains_pointer(rect) {
            ui.painter().set(
                background,
                egui::Shape::rect_filled(rect, 6.0, ACCENT_BG.get()),
            );
        }
        // La raya de la izquierda dice cómo va.
        let stripe = Rect::from_min_size(rect.min, vec2(2.0, rect.height()));
        ui.painter().rect_filled(stripe, 1.0, color);
        if go {
            events.push(Event::GoTo(task.agent_id.clone()));
        } else if response.clicked() {
            self.expanded = (!whole).then_some(task.id);
        }
    }
}
