//! Cómo se ve cada mensaje: lo dicho, el razonamiento, las herramientas y sus subagentes.

use std::collections::HashSet;
use std::path::Path;

use eframe::egui::{
    self, Color32, FontId, Frame, Margin, RichText, Sense, Stroke, TextFormat, Ui, text::LayoutJob,
};

use super::Event;
use crate::functions::chat::conversation::{Message, Role};
use crate::functions::chat::mentions;
use crate::i18n::{t, tv};
use crate::ui::image_preview;
use crate::ui::theme::{ACCENT, DANGER, LINE, MUTED, OK, TEXT, overlay};
use crate::widgets::editor::markdown;

/// Lo que se necesita para dibujar la conversación.
pub struct View<'a> {
    pub all: &'a [Message],
    pub folder: &'a Path,
    /// Los que están desplegados.
    pub open: &'a mut HashSet<u64>,
    pub events: &'a mut Vec<Event>,
}

fn wrapped(ui: &mut Ui, text: RichText) {
    ui.add(egui::Label::new(text).wrap().selectable(true));
}

/// El texto con las menciones resaltadas.
pub(super) fn marked(text: &str, font: FontId, wrap: f32) -> LayoutJob {
    let plain = TextFormat::simple(font.clone(), TEXT.get());
    let mut mention = TextFormat::simple(font, ACCENT.get());
    mention.background = ACCENT.get().gamma_multiply(0.15);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let mut at = 0;
    for span in mentions::spans(text) {
        job.append(&text[at..span.start], 0.0, plain.clone());
        at = span.end;
        job.append(&text[span], 0.0, mention.clone());
    }
    job.append(&text[at..], 0.0, plain);
    job
}

/// Una fila que se pliega; devuelve si está abierta.
fn fold(ui: &mut Ui, open: &mut HashSet<u64>, id: u64, title: RichText) -> bool {
    let shown = open.contains(&id);
    let arrow = if shown { "⏷" } else { "⏵" };
    ui.horizontal(|ui| {
        ui.label(RichText::new(arrow).size(10.0).color(MUTED.get()));
        let title = egui::Label::new(title).truncate().sense(Sense::click());
        if ui.add(title).clicked() && !open.remove(&id) {
            open.insert(id);
        }
    });
    open.contains(&id)
}

fn code(ui: &mut Ui, text: &str, color: Color32) {
    Frame::NONE
        .fill(overlay(8))
        .corner_radius(6.0)
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for line in text.lines() {
                let color = match line.chars().next() {
                    Some('+') => OK.get(),
                    Some('-') => DANGER.get(),
                    _ => color,
                };
                wrapped(ui, RichText::new(line).monospace().size(11.0).color(color));
            }
        });
}

pub fn show(ui: &mut Ui, view: &mut View, message: &Message) {
    ui.push_id(message.id, |ui| match message.role {
        Role::User => user(ui, message),
        Role::Assistant => markdown::inline(ui, &message.text, view.folder),
        Role::Thinking => {
            let title = if message.live {
                t("chat.thinking")
            } else {
                t("chat.thought")
            };
            let title = RichText::new(title).size(11.0).color(MUTED.get());
            if fold(ui, view.open, message.id, title) {
                wrapped(
                    ui,
                    RichText::new(&message.text).size(11.5).color(MUTED.get()),
                );
            }
        }
        Role::Tool => tool(ui, view, message),
        Role::Error => wrapped(
            ui,
            RichText::new(&message.text).size(12.0).color(DANGER.get()),
        ),
    });
}

fn user(ui: &mut Ui, message: &Message) {
    // La hora, encima de la burbuja y pegada a la derecha.
    if let Some(secs) = message.sent {
        let hour = crate::functions::chat::conversation::clock(secs);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            ui.label(RichText::new(hour).size(11.0).color(MUTED.get()));
        });
    }
    Frame::NONE
        .fill(overlay(10))
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some((path, range)) = &message.snippet {
                // La selección del editor, como ficha encima del texto.
                Frame::NONE
                    .fill(overlay(13))
                    .stroke(Stroke::new(1.0, LINE.get()))
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(6, 1))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.add(
                                egui::Image::new(egui::include_image!(
                                    "../../../../assets/menu/code.svg"
                                ))
                                .tint(MUTED.get())
                                .fit_to_exact_size(egui::vec2(12.0, 12.0)),
                            );
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            ui.label(RichText::new(name).size(11.0).color(TEXT.get()));
                            if let Some((first, last)) = range {
                                let lines = if first == last {
                                    format!("{first}")
                                } else {
                                    format!("{first}-{last}")
                                };
                                ui.label(RichText::new(lines).size(10.5).color(MUTED.get()));
                            }
                        })
                        .response
                        .on_hover_text(path.display().to_string());
                    });
                if !message.text.is_empty() || !message.images.is_empty() {
                    ui.add_space(4.0);
                }
            }
            if !message.images.is_empty() {
                // Las imágenes, como fichas encima del texto.
                ui.horizontal_wrapped(|ui| {
                    for (path, size) in &message.images {
                        Frame::NONE
                            .fill(overlay(13))
                            .stroke(Stroke::new(1.0, LINE.get()))
                            .corner_radius(6.0)
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let thumb = ui.add(
                                        egui::Image::new(format!("file://{}", path.display()))
                                            .fit_to_exact_size(egui::vec2(18.0, 14.0))
                                            .corner_radius(2.0),
                                    );
                                    image_preview::on_click(thumb, path);
                                    let name =
                                        path.file_name().unwrap_or_default().to_string_lossy();
                                    let name =
                                        ui.label(RichText::new(name).size(11.0).color(TEXT.get()));
                                    image_preview::on_click(name, path);
                                    ui.label(RichText::new(size).size(10.5).color(MUTED.get()));
                                });
                            });
                    }
                });
                if !message.text.is_empty() {
                    ui.add_space(4.0);
                }
            }
            if !message.text.is_empty() {
                let job = marked(
                    &message.text,
                    FontId::proportional(12.0),
                    ui.available_width(),
                );
                ui.add(egui::Label::new(job).wrap().selectable(true));
            }
        });
}

/// La herramienta que lanza un subagente.
pub(super) fn is_subagent(message: &Message) -> bool {
    matches!(message.text.as_str(), "Agent" | "Task")
}

/// En qué está un subagente: `running`, `completed`, `failed` o `stopped`.
pub(super) fn subagent_state(message: &Message) -> &str {
    match &message.task {
        Some(task) => task.status.as_str(),
        None if message.result.is_none() => "running",
        None if message.failed => "failed",
        None => "completed",
    }
}

fn subagent_status(message: &Message) -> String {
    let status = subagent_state(message);
    let word = t(match status {
        "running" => "chat.subRunning",
        "completed" => "chat.subDone",
        "failed" => "chat.subFailed",
        _ => "chat.subStopped",
    });
    match message.task.as_ref().filter(|task| task.tools > 0) {
        Some(task) => format!(
            "{} · {word}",
            tv("chat.subTools", &[("n", &task.tools.to_string())])
        ),
        None => word.to_owned(),
    }
}

fn tool(ui: &mut Ui, view: &mut View, message: &Message) {
    Frame::NONE
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(8.0)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let subagent = is_subagent(message);
            let name = match &message.sub {
                Some(sub) if subagent => sub.as_str(),
                _ => message.text.as_str(),
            };
            let mut title = format!("{name}  {}", message.detail.replace('\n', " "));
            if subagent {
                title = format!("{title}  — {}", subagent_status(message));
            }
            let color = if message.failed {
                DANGER.get()
            } else {
                TEXT.get()
            };
            let title = RichText::new(title).size(11.5).color(color);
            if !fold(ui, view.open, message.id, title) {
                return;
            }
            if let Some(file) = &message.file {
                let link = RichText::new(file).size(11.0).color(ACCENT.get());
                if ui
                    .add(egui::Label::new(link).wrap().sense(Sense::click()))
                    .clicked()
                {
                    view.events.push(Event::OpenFile(file.into()));
                }
            }
            if subagent {
                let all = view.all;
                for child in all
                    .iter()
                    .filter(|m| m.parent.is_some() && m.parent == message.tool)
                {
                    show(ui, view, child);
                }
            } else if !message.body.is_empty() {
                code(ui, &message.body, TEXT.get());
            }
            if let Some(result) = message.result.as_deref().filter(|r| !r.is_empty()) {
                let color = if message.failed {
                    DANGER.get()
                } else {
                    MUTED.get()
                };
                let shown: String = result.lines().take(40).collect::<Vec<_>>().join("\n");
                code(ui, &shown, color);
            }
        });
}
