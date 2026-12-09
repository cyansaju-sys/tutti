//! El apartado «Consumo e historial de IA»: por agente, las barras de sus límites o los tokens de
//! la sesión y, debajo, las sesiones del proyecto. Cada sección se pliega.

pub mod history;

use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, ScrollArea, Sense, Ui, vec2};

use crate::functions::ai::history::Session;
use crate::functions::ai::usage::{self, Usage};
use crate::functions::system::storage;
use crate::i18n::{t, tv};
use crate::ui::glyphs::chevron;
use crate::ui::theme::{ACCENT, DANGER, LINE, MUTED, TEXT, WARNING, overlay};
use crate::widgets::features::agents::icon;

/// Anthropic limita las consultas frecuentes.
const REFRESH: Duration = Duration::from_secs(60);

/// Las secciones plegadas, con la clave de la app anterior.
const COLLAPSED: &str = "collapsed";
const HEADER: f32 = 24.0;
/// Aire entre las dos secciones.
const BETWEEN: f32 = 4.0;

pub enum Event {
    /// Retomar la sesión en una terminal.
    Resume {
        session: Session,
        title: String,
    },
    Error(String),
}

fn folded() -> serde_json::Map<String, serde_json::Value> {
    storage::setting(COLLAPSED)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn is_open(folded: &serde_json::Map<String, serde_json::Value>, id: &str) -> bool {
    folded.get(id).and_then(|v| v.as_bool()) != Some(true)
}

/// La cabecera de una sección; devuelve si está abierta.
fn section(ui: &mut Ui, id: &str, title: &str, count: usize) -> bool {
    let mut folded = folded();
    let open = is_open(&folded, id);
    let (row, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::click());
    let y = row.center().y;
    chevron(
        ui.painter(),
        egui::pos2(row.left() + 6.0, y),
        open,
        MUTED.get(),
    );
    let color = if response.hovered() {
        ACCENT.get()
    } else {
        MUTED.get()
    };
    let text = if count > 0 {
        format!("{}  {count}", title.to_uppercase())
    } else {
        title.to_uppercase()
    };
    ui.painter().text(
        egui::pos2(row.left() + 18.0, y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(11.0),
        color,
    );
    if response.clicked() {
        folded.insert(id.to_owned(), open.into());
        storage::set_setting(COLLAPSED, folded.into());
    }
    open
}

#[derive(Default)]
pub struct UsagePanel {
    data: Option<Result<Vec<Usage>, String>>,
    asking: Option<Receiver<Result<Vec<Usage>, String>>>,
    asked: Option<Instant>,
    history: history::History,
    events: Vec<Event>,
}

fn muted(ui: &mut Ui, text: impl Into<String>, size: f32) {
    let text = RichText::new(text.into()).size(size).color(MUTED.get());
    ui.add(egui::Label::new(text).wrap());
}

fn limit(ui: &mut Ui, limit: &usage::Limit, now: u64) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(&limit.label).size(12.0).color(TEXT.get()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let percent = format!("{:.0}%", limit.percent);
            ui.label(RichText::new(percent).size(12.0).color(TEXT.get()));
        });
    });
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(track, 3.0, overlay(18));
    let color = if limit.percent >= 85.0 {
        DANGER.get()
    } else if limit.percent >= 60.0 {
        WARNING.get()
    } else {
        ACCENT.get()
    };
    let mut filled = track;
    filled.set_width(track.width() * (limit.percent / 100.0).clamp(0.0, 1.0));
    ui.painter().rect_filled(filled, 3.0, color);
    // Sin fecha de reinicio conocida no se dice nada.
    if limit.resets_at > 0 {
        let left = usage::delta(limit.resets_at.saturating_sub(now));
        muted(ui, tv("us.resets", &[("delta", &left)]), 10.0);
    }
}

fn card(ui: &mut Ui, agent: &Usage, now: u64) {
    ui.horizontal(|ui| {
        let (logo, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        icon::paint(ui, logo, &agent.name, &agent.command);
        muted(ui, agent.name.as_str(), 12.0);
    });
    for l in &agent.limits {
        limit(ui, l, now);
    }
    if let Some((used, end)) = agent.window.filter(|(_, end)| *end > now) {
        let text = tv("us.tokens", &[("n", &usage::tokens(used))]);
        let left = usage::delta(end - now);
        let resets = tv("us.resets", &[("delta", &left)]);
        muted(
            ui,
            format!("{text} {} · {resets}", t("us.currentSession")),
            11.0,
        );
    }
    if agent.limits.is_empty() && !agent.note.is_empty() {
        muted(ui, agent.note.as_str(), 11.0);
    }
}

impl UsagePanel {
    fn refresh(&mut self, ctx: &egui::Context) {
        if let Some(result) = &self.asking
            && let Ok(data) = result.try_recv()
        {
            self.data = Some(data);
            self.asking = None;
        }
        let due = self.asked.is_none_or(|at| at.elapsed() >= REFRESH);
        if due && self.asking.is_none() {
            let (send, receive) = channel();
            let wake = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(usage::collect());
                wake.request_repaint();
            });
            self.asking = Some(receive);
            self.asked = Some(Instant::now());
        }
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// `copilot` es su tarjeta, si está encendido: su cupo no lo da el puente.
    pub fn show(&mut self, ui: &mut Ui, project: Option<&Path>, copilot: Option<&Usage>) {
        self.refresh(ui.ctx());
        self.history.refresh(ui.ctx(), project);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if section(ui, "usage", t("us.usage"), 0) {
                    // Con el historial abierto se le deja la mitad; plegado, baja hasta el fondo.
                    let fill = !is_open(&folded(), "history");
                    let height = if fill {
                        let below = HEADER + BETWEEN + 2.0 * ui.spacing().item_spacing.y;
                        (ui.available_height() - below).max(0.0)
                    } else {
                        ui.available_height() * 0.5
                    };
                    self.limits(ui, height, fill, copilot);
                }
                ui.add_space(BETWEEN);
                if section(ui, "history", t("us.history"), self.history.count()) {
                    self.history.show(ui, &mut self.events);
                }
            });
        self.history.dialogs(ui.ctx(), &mut self.events);
        ui.ctx().request_repaint_after(history_tick());
    }

    fn limits(&self, ui: &mut Ui, height: f32, fill: bool, copilot: Option<&Usage>) {
        let top = ui.cursor().top();
        let agents = match &self.data {
            Some(Ok(agents)) => agents.as_slice(),
            _ => &[],
        };
        match &self.data {
            None => muted(ui, t("us.reading"), 11.0),
            Some(Err(error)) => muted(ui, error.as_str(), 11.0),
            Some(Ok(_)) if agents.is_empty() && copilot.is_none() => {
                muted(ui, t("us.noAgents"), 11.0);
            }
            Some(Ok(_)) => {}
        }
        let now = usage::now_ms();
        ScrollArea::vertical()
            .id_salt("usage")
            .max_height(height - (ui.cursor().top() - top))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (i, agent) in agents.iter().chain(copilot).enumerate() {
                    if i > 0 {
                        let (line, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
                        ui.painter().hline(
                            line.x_range(),
                            line.center().y,
                            egui::Stroke::new(1.0, LINE.get()),
                        );
                    }
                    card(ui, agent, now);
                }
            });
        // Lo que sobre se queda en blanco, para que lo de abajo no suba.
        if fill {
            let left = height - (ui.cursor().top() - top);
            ui.add_space(left.max(0.0));
        }
    }
}

/// Para que el historial se vuelva a leer aunque no se toque nada.
fn history_tick() -> Duration {
    Duration::from_secs(30)
}
