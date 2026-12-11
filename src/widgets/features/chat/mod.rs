//! El chat del modo agente: la conversación y su caja de escritura.

mod aside;
mod composer;
pub mod customize;
mod message;
mod picker;
mod requests;
mod sessions;
pub mod toolbar;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use eframe::egui::{self, Frame, Id, Margin, RichText, ScrollArea, Ui, vec2};

use crate::functions::ai::history::Session;
use crate::functions::ai::usage::tokens;
use crate::functions::chat::recall::Recall;
use crate::functions::chat::{self, Agent, Chat, Role};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::theme::{ACCENT, MUTED, TEXT, overlay};
use crate::widgets::features::agents::icon;
use crate::widgets::features::usage::history::History;

use self::customize::Item;

/// El ancho máximo de la conversación, como en la app anterior.
const MAX_WIDTH: f32 = 760.0;
/// Desde este ancho de ventana la conversación ocupa todo el ancho.
const WIDE_SCREEN: f32 = 1600.0;

pub enum Event {
    OpenFile(PathBuf),
    /// Una sesión de la columna que hay que retomar.
    Resume {
        session: Session,
        title: String,
    },
    Error(String),
    /// Abrir un apartado de «Personalización».
    Customize(Item),
}

/// Lo que se sabe del proyecto donde trabaja el agente.
pub struct Place<'a> {
    pub project: &'a Path,
    pub branch: Option<&'a str>,
    /// La columna de chats no cabe: la cabecera ofrece empezar otro.
    pub compact: bool,
    /// El archivo abierto en el editor: va con el chat como contexto.
    pub file: Option<&'a Path>,
    /// Líneas seleccionadas en el editor y la selección, para poder descartarla.
    pub selected: Option<((usize, usize), (usize, usize))>,
}

/// Lo de la interfaz que es propio de cada conversación.
#[derive(Default)]
struct View {
    input: String,
    /// Por dónde va quien recorre con ↑ y ↓ lo enviado antes.
    recall: Recall,
    /// Mensajes desplegados.
    open: HashSet<u64>,
    draft: requests::Draft,
    list: composer::List,
    /// El buscador de modelos de «/models», si está abierto.
    models: Option<picker::Pick>,
    /// El tamaño de cada imagen adjunta.
    sizes: HashMap<PathBuf, String>,
    /// La selección del editor que se quitó del chat con la ×.
    dropped: Option<(usize, usize)>,
    /// La selección que va con el próximo mensaje: archivo y líneas.
    snippet: Option<(PathBuf, (usize, usize))>,
    /// Lo escrito en la pregunta al margen.
    aside: String,
    /// La imagen pegada que se está guardando.
    pasting: Option<Receiver<Result<PathBuf, String>>>,
}

#[derive(Default)]
pub struct ChatPanel {
    views: HashMap<u64, View>,
    history: History,
    /// Hay que llevar el teclado a la caja de la conversación de delante.
    focus: bool,
    /// Y a la de la pregunta al margen.
    focus_aside: bool,
    /// Cuántos hay de cada apartado de «Personalización», y cuándo se contaron.
    counted: Option<(PathBuf, Instant, HashMap<Item, usize>)>,
    /// Las cajas que hay en pantalla.
    inputs: Vec<Id>,
    events: Vec<Event>,
    /// El dictado por voz, y la conversación a la que van las frases.
    dictation: crate::functions::system::voice::Dictation,
    dictating: u64,
}

/// Centra el contenido en una columna de como mucho `MAX_WIDTH`; en pantallas grandes, sin tope.
fn column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    centered(ui, true, add);
}

/// Como `column`, pero con el tope de `MAX_WIDTH` en cualquier pantalla: la caja de mensaje.
fn narrow(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    centered(ui, false, add);
}

fn centered(ui: &mut Ui, grow: bool, add: impl FnOnce(&mut Ui)) {
    let wide = grow && ui.ctx().content_rect().width() >= WIDE_SCREEN;
    let width = if wide {
        ui.available_width()
    } else {
        ui.available_width().min(MAX_WIDTH)
    };
    let side = (ui.available_width() - width) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui);
        });
    });
}

impl ChatPanel {
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| self.inputs.iter().any(|&id| m.has_focus(id)))
    }

    /// Deja un texto en la caja (una ruta, una selección) sin enviarlo.
    pub fn insert(&mut self, chat: &Chat, text: &str) {
        let input = &mut self.views.entry(chat.id).or_default().input;
        if !input.is_empty() && !input.ends_with(char::is_whitespace) {
            input.push(' ');
        }
        input.push_str(text);
        self.focus = true;
    }

    fn new_session(&mut self, chat: &mut Chat, agent: Agent) {
        chat.new_session(agent);
        self.focus = true;
    }

    /// La conversación, ocupando el espacio disponible.
    pub fn show(&mut self, ui: &mut Ui, chat: &mut Chat, place: &Place) {
        self.inputs.clear();
        // Lo de las conversaciones cerradas se olvida.
        self.views
            .retain(|id, _| chat.tabs().iter().any(|t| t.id == *id));
        let id = chat.id;
        let mut view = self.views.remove(&id).unwrap_or_default();
        let focus = std::mem::take(&mut self.focus);
        // Archivos soltados sobre la ventana.
        let dropped: Vec<PathBuf> = ui.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_images(chat, dropped);
        }
        ui.push_id(("chat-slot", id), |ui| {
            if chat.aside_open && self.aside(ui, chat, place.project, &mut view) {
                return;
            }
            if place.compact {
                self.compact_header(ui, chat);
            }
            if chat.conversation.messages.is_empty() && !chat.conversation.running {
                self.empty(ui, chat, place, &mut view, focus);
                return;
            }
            egui::Panel::bottom(Id::unique(("chat-composer", id)))
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 10)))
                .show(ui, |ui| {
                    narrow(ui, |ui| {
                        requests::show(ui, chat, &mut view.draft, place.project);
                        self.composer(ui, chat, place, &mut view, focus);
                    });
                });
            let revision = chat.conversation.revision();
            ScrollArea::vertical()
                .id_salt("chat-messages")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.push_id(("chat", revision > 0), |ui| {
                        Frame::NONE
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                column(ui, |ui| self.messages(ui, chat, place.project, &mut view));
                            });
                    });
                });
        });
        self.views.insert(id, view);
    }

    /// Sin sitio para la columna de chats.
    fn compact_header(&mut self, ui: &mut Ui, chat: &mut Chat) {
        Frame::NONE
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if dialog::button(ui, t("chat.newChat"), Kind::Ghost, true).clicked() {
                        self.new_session(chat, chat.conversation.agent);
                    }
                });
            });
    }

    /// Sin mensajes: el saludo en el centro y la caja abajo, donde sigue al conversar.
    fn empty(&mut self, ui: &mut Ui, chat: &mut Chat, place: &Place, view: &mut View, focus: bool) {
        egui::Panel::bottom(Id::unique(("chat-composer", chat.id)))
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 10)))
            .show(ui, |ui| {
                narrow(ui, |ui| {
                    chips(ui, chat, place);
                    ui.add_space(6.0);
                    self.composer(ui, chat, place, view, focus);
                });
            });
        // El saludo, justo en el centro del espacio que queda (unos 50 px de alto).
        ui.add_space((ui.available_height() * 0.5 - 25.0).max(8.0));
        ui.vertical_centered(|ui| {
            let name = chat::user_name();
            let greeting = if name.is_empty() {
                t("hub.greetingNoName").to_owned()
            } else {
                tv("hub.greeting", &[("name", name)])
            };
            let greeting = RichText::new(greeting).size(26.0).strong();
            ui.label(greeting.color(TEXT.get()));
            let sub = RichText::new(t("chat.buildSub")).size(12.0);
            ui.label(sub.color(MUTED.get()));
        });
    }

    fn messages(&mut self, ui: &mut Ui, chat: &Chat, project: &Path, view: &mut View) {
        ui.spacing_mut().item_spacing = vec2(6.0, 12.0);
        let conversation = &chat.conversation;
        let mut shown = message::View {
            all: &conversation.messages,
            folder: project,
            open: &mut view.open,
            events: &mut self.events,
        };
        // Lo de los subagentes va dentro de su herramienta.
        for one in conversation.messages.iter().filter(|m| m.parent.is_none()) {
            message::show(ui, &mut shown, one);
        }
        let writing = conversation
            .messages
            .last()
            .is_some_and(|m| m.live && m.role == Role::Assistant);
        if conversation.running && !writing {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0).color(ACCENT.get()));
                ui.label(
                    RichText::new(t("chat.thinking"))
                        .size(11.0)
                        .color(MUTED.get()),
                );
            });
        }
    }
}

/// Encima de la caja vacía: el agente (un clic lo cambia) y dónde va a trabajar.
fn chips(ui: &mut Ui, chat: &mut Chat, place: &Place) {
    ui.horizontal(|ui| {
        let agent = chat.conversation.agent;
        let mut picked = None;
        let chip = Frame::NONE
            .fill(overlay(13))
            .corner_radius(12.0)
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    logo(ui, agent);
                    let name = RichText::new(agent.name()).size(11.5).color(TEXT.get());
                    ui.add(egui::Label::new(name).selectable(false));
                    ui.add(
                        egui::Image::new(egui::include_image!(
                            "../../../../assets/menu/expand_more.svg"
                        ))
                        .tint(MUTED.get())
                        .fit_to_exact_size(vec2(13.0, 13.0)),
                    );
                });
            });
        let chip = chip.response.interact(egui::Sense::click());
        let tip = match agent {
            Agent::OpenCode => format!("{} · {}", t("oc.powered"), t("chat.switchAgent")),
            _ => t("chat.switchAgent").to_owned(),
        };
        let chip = chip.on_hover_text(tip);
        // Una lista con todos: el logo, el nombre y la marca en el de ahora.
        egui::Popup::menu(&chip)
            .gap(4.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .info(egui::UiStackInfo::new(egui::UiKind::Menu))
            .show(|ui| {
                ui.set_width(160.0);
                for option in chat::conversation::AGENTS {
                    let (rect, response) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 28.0),
                        egui::Sense::click(),
                    );
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 6.0, overlay(18));
                    }
                    let mut inner = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    inner.spacing_mut().item_spacing.x = 8.0;
                    logo(&mut inner, option);
                    let name = RichText::new(option.name()).size(12.0).color(TEXT.get());
                    inner.add(egui::Label::new(name).selectable(false));
                    if option == agent {
                        inner.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Image::new(egui::include_image!(
                                    "../../../../assets/menu/check.svg"
                                ))
                                .tint(ACCENT.get())
                                .fit_to_exact_size(vec2(14.0, 14.0)),
                            );
                        });
                    }
                    if response.clicked() && option != agent {
                        picked = Some(option);
                    }
                }
            });
        if let Some(option) = picked {
            // Aún sin mensajes: se cambia sin abrir otra.
            chat.new_session(option);
        }
        ui.add_space(6.0);
        small_icon(
            ui,
            egui::include_image!("../../../../assets/menu/folder.svg"),
        );
        let name = place.project.file_name().unwrap_or_default();
        let name = RichText::new(name.to_string_lossy()).size(11.5);
        ui.label(name.color(MUTED.get()))
            .on_hover_text(place.project.display().to_string());
        if let Some(branch) = place.branch {
            ui.label(RichText::new("/").size(11.5).color(overlay(60)));
            small_icon(
                ui,
                egui::include_image!("../../../../assets/menu/branch.svg"),
            );
            ui.label(RichText::new(branch).size(11.5).color(MUTED.get()));
        }
    });
}

/// El logo del agente, de 14 px.
fn logo(ui: &mut Ui, agent: Agent) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
    if agent == Agent::OpenCode {
        // Con otro nombre no lleva el logo de OpenCode, sino el de Tutti.
        egui::Image::new(egui::include_image!("../../../../assets/logo.svg")).paint_at(ui, rect);
        return;
    }
    icon::paint(ui, rect, agent.name(), agent.command());
}

fn small_icon(ui: &mut Ui, source: egui::ImageSource<'_>) {
    ui.add(
        egui::Image::new(source)
            .tint(MUTED.get())
            .fit_to_exact_size(vec2(13.0, 13.0)),
    );
}

/// Lo gastado: el coste (Claude) o los tokens (Codex).
fn spent(ui: &mut Ui, chat: &Chat) {
    let spent = chat.conversation.spent;
    let total = spent.input + spent.output + spent.cache_read + spent.cache_write;
    if total == 0 {
        return;
    }
    let label = if spent.cost > 0.0 {
        format!("${:.2}", spent.cost)
    } else {
        tv("us.tokens", &[("n", &tokens(total))])
    };
    let read = spent.input + spent.cache_read + spent.cache_write;
    let cache = (spent.cache_read * 100).checked_div(read).unwrap_or(0);
    let tip = tv(
        "chat.usageTip",
        &[
            ("input", &tokens(spent.input)),
            ("output", &tokens(spent.output)),
            ("cache", &cache.to_string()),
        ],
    );
    small_icon(
        ui,
        egui::include_image!("../../../../assets/menu/schedule.svg"),
    );
    ui.label(RichText::new(label).size(11.0).color(MUTED.get()))
        .on_hover_text(tip);
}

#[cfg(test)]
#[path = "../../../../tests/widgets/features/chat/mod.rs"]
mod tests;
