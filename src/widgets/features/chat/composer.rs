//! La caja de escritura: el texto, las listas de «/» y «@», adjuntos, modo y modelo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

use eframe::egui::{
    self, Align, EventFilter, Frame, Id, ImageSource, Key, Layout, Margin, Modifiers, Popup, Rect,
    RectAlign, Response, RichText, ScrollArea, Sense, Stroke, Ui, UiKind, pos2, vec2,
};

use super::{ChatPanel, Event, View, message, picker, spent};
use crate::functions::chat::images;
use crate::functions::chat::mentions::{self, Group, HASH, Item, SLASH};
use crate::functions::chat::models as chat_models;
use crate::functions::chat::recall;
use crate::functions::chat::{Agent, Chat, MODES, Mode, Role, aside_question};
use crate::functions::system::voice::{self, Event as Dictated};
use crate::i18n::{t, tv};
use crate::ui::image_preview;
use crate::ui::theme::{ACCENT, ACCENT_BG, BG, DANGER, LINE, MUTED, PANEL, TEXT, overlay};
use crate::widgets::layout::menu;

/// Cuántas filas enseña como mucho la lista de «/» y «@».
const SHOWN: usize = 50;
const ROW: f32 = 36.0;

/// El estado de las listas de «/», «@» y «#».
#[derive(Default)]
pub struct List {
    selected: usize,
    /// El texto con el que se cerró con Esc: hasta que cambie no vuelve.
    dismissed: Option<String>,
    /// El texto con el que se eligió la fila de ahora.
    seen: String,
    /// El botón «/» abrió la lista con la caja vacía, sin escribir nada.
    button: bool,
    /// Lo del grupo que se está viendo, para no releer el proyecto en cada fotograma.
    items: Option<(Group, bool, Vec<Item>)>,
    /// Los grupos de «#» o «/» que tienen algo, mientras su lista está abierta.
    groups: Option<(char, Vec<Group>)>,
}

struct Row {
    label: String,
    detail: String,
    /// El texto de la caja si se elige.
    result: String,
}

/// Lo que se está escribiendo para elegir de una lista.
#[derive(PartialEq, Debug)]
enum Query<'a> {
    /// «/algo» al principio.
    Slash(&'a str),
    /// «#algo» como última palabra, sin grupo todavía.
    Hash(&'a str),
    /// Dentro de un grupo («#specs:algo», «/mcp:algo») o los archivos de «@».
    Group(Group, &'a str),
}

/// La lista que toca y lo que hay delante de ella en la caja.
fn query(input: &str) -> Option<(&str, Query<'_>)> {
    let start = input
        .char_indices()
        .rfind(|(_, c)| c.is_whitespace())
        .map_or(0, |(at, c)| at + c.len_utf8());
    let (before, last) = input.split_at(start);
    if let Some(word) = last.strip_prefix('@') {
        return Some((before, Query::Group(Group::File, word)));
    }
    let slash = before.is_empty() && last.starts_with('/');
    let word = last.strip_prefix(if slash { '/' } else { '#' })?;
    if let Some((group, filter)) = word.split_once(':') {
        return Some((before, Query::Group(Group::parse(group)?, filter)));
    }
    let query = if slash {
        Query::Slash(word)
    } else {
        Query::Hash(word)
    };
    Some((before, query))
}

/// Las filas de un grupo que contienen `filter`; elegir una deja su mención (o la ruta, con «@»).
fn group_rows(group: Group, items: &[Item], filter: &str, prefix: &str) -> Vec<Row> {
    let lower = filter.to_lowercase();
    let mut rows: Vec<Row> = items
        .iter()
        .filter(|i| i.name.to_lowercase().contains(&lower))
        .take(SHOWN)
        .map(|i| Row {
            label: i.name.clone(),
            detail: i.detail.clone(),
            result: format!("{prefix}{} ", i.name),
        })
        .collect();
    if mentions::can_create(group) && !prefix.ends_with('@') {
        let name = mentions::new_name(group, filter);
        if !name.is_empty() && !items.iter().any(|i| i.name == name) {
            rows.push(Row {
                label: tv("chat.createNew", &[("name", &name)]),
                detail: t(group.label()).to_owned(),
                result: format!("{prefix}{name} "),
            });
        } else if filter.is_empty() && items.is_empty() {
            // Sin nada que elegir: avisa de que escribir un nombre lo crea.
            rows.push(Row {
                label: t("chat.createHint").to_owned(),
                detail: t(group.label()).to_owned(),
                result: prefix.to_owned(),
            });
        }
    }
    rows
}

/// Los grupos que se listan: con «#» salen todos; con «/» solo los que tienen algo en el proyecto
/// (aunque escribirlo a mano sigue abriendo su grupo).
fn available(project: &Path, list: &mut List, trigger: char, all: &[Group]) -> Vec<Group> {
    if list.groups.as_ref().is_none_or(|(t, _)| *t != trigger) {
        let found = all
            .iter()
            .copied()
            .filter(|&g| trigger == '#' || !mentions::items(project, g).is_empty())
            .collect();
        list.groups = Some((trigger, found));
    }
    list.groups
        .as_ref()
        .map_or_else(Vec::new, |(_, g)| g.clone())
}

/// Las filas que abren un grupo.
fn openers(groups: &[Group], filter: &str, before: &str, trigger: char) -> Vec<Row> {
    let filter = filter.to_lowercase();
    groups
        .iter()
        .filter(|g| g.id().starts_with(&filter))
        .map(|g| Row {
            label: format!("{trigger}{}", g.id()),
            detail: t(g.label()).to_owned(),
            result: format!("{before}{trigger}{}:", g.id()),
        })
        .collect()
}

fn composer_id(tab: u64) -> Id {
    Id::unique(("chat-input", tab))
}

/// El nombre y la explicación de un modo, con su icono.
fn mode_icon(mode: Mode) -> ImageSource<'static> {
    match mode {
        Mode::Manual => egui::include_image!("../../../../assets/menu/hand.svg"),
        Mode::Edit => egui::include_image!("../../../../assets/menu/code.svg"),
        Mode::Plan => egui::include_image!("../../../../assets/menu/checklist.svg"),
        Mode::Explorer => egui::include_image!("../../../../assets/menu/explore.svg"),
        Mode::Auto => egui::include_image!("../../../../assets/menu/bolt.svg"),
    }
}

pub(super) fn tinted(
    source: ImageSource<'static>,
    size: f32,
    color: egui::Color32,
) -> egui::Image<'static> {
    egui::Image::new(source)
        .tint(color)
        .fit_to_exact_size(vec2(size, size))
}

/// Un botón de icono de 22 px.
pub(super) fn icon_button(ui: &mut Ui, source: ImageSource<'static>, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let color = if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, overlay(18));
        TEXT.get()
    } else {
        MUTED.get()
    };
    tinted(source, 16.0, color)
        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
    response.on_hover_text(tip)
}

/// El botón de enviar (o detener): un cuadro relleno de acento.
pub(super) fn send_button(
    ui: &mut Ui,
    source: ImageSource<'static>,
    tip: &str,
    enabled: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let fill = if enabled {
        ACCENT.get()
    } else {
        ACCENT.get().gamma_multiply(0.4)
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 6.0, overlay(35));
    }
    tinted(source, 15.0, BG.get())
        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(15.0, 15.0)));
    response.on_hover_text(tip).clicked() && enabled
}

/// Una lista flotante encima de `anchor`.
fn above(anchor: &Response, width: f32, add: impl FnOnce(&mut Ui)) {
    Popup::menu(anchor)
        .align(RectAlign::TOP_START)
        .gap(6.0)
        // Las filas la cierran al elegirlas; la barra del esfuerzo la deja abierta.
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .info(egui::UiStackInfo::new(UiKind::Menu))
        .show(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
}

fn header(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(text).size(11.0).color(MUTED.get()));
    });
    ui.add_space(2.0);
}

/// Una fila con nombre y explicación debajo, y la marca si es la elegida.
fn two_lines(
    ui: &mut Ui,
    icon: Option<ImageSource<'static>>,
    name: &str,
    detail: &str,
    selected: bool,
    checked: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
    }
    let mut left = rect.left() + 10.0;
    if let Some(icon) = icon {
        let center = pos2(left + 8.0, rect.center().y);
        tinted(icon, 16.0, MUTED.get())
            .paint_at(ui, Rect::from_center_size(center, vec2(16.0, 16.0)));
        left += 28.0;
    }
    let right = rect.right() - if checked { 30.0 } else { 8.0 };
    let clip = Rect::from_min_max(pos2(left, rect.top()), pos2(right, rect.bottom()));
    let painter = ui.painter_at(clip);
    let y = if detail.is_empty() {
        rect.center().y - 7.0
    } else {
        rect.top() + 4.0
    };
    painter.text(
        pos2(left, y),
        egui::Align2::LEFT_TOP,
        name,
        egui::FontId::proportional(12.0),
        TEXT.get(),
    );
    painter.text(
        pos2(left, rect.top() + 20.0),
        egui::Align2::LEFT_TOP,
        detail,
        egui::FontId::proportional(10.5),
        MUTED.get(),
    );
    if checked {
        let center = pos2(rect.right() - 17.0, rect.center().y);
        tinted(
            egui::include_image!("../../../../assets/menu/check.svg"),
            15.0,
            ACCENT.get(),
        )
        .paint_at(ui, Rect::from_center_size(center, vec2(15.0, 15.0)));
    }
    if response.clicked() {
        ui.close_kind(UiKind::Menu);
    }
    response
}

/// El diálogo para elegir modelo (la píldora y «/models»). En Tutti Code va con «Recientes» y un
/// apartado por proveedor; en los demás, la lista seguida con la explicación de cada uno.
fn models(ui: &Ui, chat: &mut Chat, view: &mut View) {
    let Some(pick) = &mut view.models else {
        return;
    };
    let list = chat.models().to_vec();
    let current = chat.model().cloned();
    let effort = chat.effort();
    let efforts = current.as_ref().map_or(&[][..], |m| m.efforts.as_slice());
    let mut level = None;
    let current = current.as_ref().map_or("", |m| m.value.as_str());
    let grouped = chat.conversation.agent == Agent::OpenCode;
    let providers: Vec<String> = list
        .iter()
        .map(|m| chat_models::provider_name(&m.description))
        .collect();
    // Al buscar no se repiten los recientes.
    let recent = if grouped && pick.query().trim().is_empty() {
        chat.recent_models()
    } else {
        Vec::new()
    };
    let rows = chat_models::rows(&list, &recent);
    let items: Vec<_> = rows
        .iter()
        .map(|&(is_recent, at)| picker::Item {
            label: &list[at].name,
            detail: match (grouped, is_recent) {
                (false, _) => &list[at].description,
                (true, true) => &providers[at],
                (true, false) => "",
            },
            section: match (grouped, is_recent) {
                (false, _) => "",
                (true, true) => t("oc.recent"),
                (true, false) => &providers[at],
            },
            right: "",
            tone: picker::Tone::Muted,
            checked: list[at].value == current,
        })
        .collect();
    let hint = t("oc.searchModel");
    let chosen = picker::show_with_footer(ui.ctx(), "chat-models", hint, &items, pick, |ui| {
        if let Some(effort) = &effort {
            menu::separator(ui);
            let at = efforts.iter().position(|e| e == effort);
            level = effort_row(ui, effort, at.unwrap_or(0), efforts.len());
        }
    });
    if let Some(level) = level {
        chat.set_effort(&efforts[level]);
    }
    if let Some(chosen) = chosen {
        if let Some(at) = chosen {
            chat.set_model(&list[rows[at].1].value);
        }
        view.models = None;
    }
}

/// «/mcp»: los servidores MCP con su estado. Elegir uno (Enter, clic o espacio) lo desconecta si
/// está conectado y lo conecta si no; donde el agente no los mantiene vivos, lo reinicia.
fn mcp(ui: &Ui, chat: &mut Chat, view: &mut View) {
    let Some(pick) = &mut view.mcp else {
        return;
    };
    let servers = chat.mcp_servers().to_vec();
    let toggle = chat.mcp_can_toggle();
    let busy = chat.mcp_busy();
    let rights: Vec<String> = servers
        .iter()
        .map(|s| match s.status.as_str() {
            "" => String::new(),
            "connected" => format!("{} ✓", t("chat.mcp.connected")),
            status => match t(&format!("chat.mcp.{status}")) {
                "" => status.to_owned(),
                text => text.to_owned(),
            },
        })
        .collect();
    let items: Vec<_> = servers
        .iter()
        .zip(&rights)
        .map(|(s, right)| picker::Item {
            label: &s.name,
            detail: &s.error,
            section: "",
            right,
            tone: match s.status.as_str() {
                "connected" => picker::Tone::Ok,
                "failed" => picker::Tone::Bad,
                "pending" | "needs-auth" => picker::Tone::Warn,
                _ => picker::Tone::Muted,
            },
            checked: false,
        })
        .collect();
    let hint = match (servers.is_empty(), busy) {
        (true, true) => t("chat.mcpLoading"),
        (true, false) => t("chat.mcpEmpty"),
        _ => t("chat.mcpSearch"),
    };
    let pressed = picker::show_keys(ui.ctx(), "chat-mcp", hint, &items, pick, toggle);
    let at = match pressed {
        Some(picker::Pressed::Close) => {
            view.mcp = None;
            return;
        }
        Some(picker::Pressed::Enter(at) | picker::Pressed::Space(at)) if !busy => at,
        _ => return,
    };
    let action = match (toggle, servers[at].status.as_str()) {
        (false, _) => "restart",
        (true, "disabled") => "connect",
        (true, _) => "disconnect",
    };
    chat.mcp_request(action, Some(&servers[at].name));
}

impl ChatPanel {
    fn rows(
        chat: &mut Chat,
        project: &Path,
        list: &mut List,
        input: &str,
    ) -> Option<(&'static str, Vec<Row>)> {
        let Some((before, query)) = query(input) else {
            list.items = None;
            list.groups = None;
            return None;
        };
        Some(match query {
            Query::Slash(word) => {
                let groups = available(project, list, '/', &SLASH);
                let mut rows = openers(&groups, word, before, '/');
                let word = word.to_lowercase();
                rows.extend(
                    chat.commands()
                        .unwrap_or_default()
                        .iter()
                        .filter(|c| c.name.to_lowercase().contains(&word))
                        .take(SHOWN)
                        .map(|c| Row {
                            label: format!("/{} {}", c.name, c.hint),
                            detail: c.description.clone(),
                            result: format!("/{} ", c.name),
                        }),
                );
                (t("chat.commandsTitle"), rows)
            }
            Query::Hash(word) => {
                let groups = available(project, list, '#', &HASH);
                ("#", openers(&groups, word, before, '#'))
            }
            Query::Group(group, filter) => {
                let at = input[before.len()..].starts_with('@');
                if list
                    .items
                    .as_ref()
                    .is_none_or(|(g, a, _)| *g != group || *a != at)
                {
                    let mut items = mentions::items(project, group);
                    // «@» sí las ofrece, y con ellas las carpetas; «#file» y «#dir» no.
                    if at && group == Group::File {
                        let files = std::mem::take(&mut items);
                        items = mentions::items(project, Group::Dir);
                        items.extend(files);
                    }
                    if !at && matches!(group, Group::File | Group::Dir) {
                        items.retain(|i| !mentions::is_agent_config(&i.name));
                    }
                    list.items = Some((group, at, items));
                }
                let items = list.items.as_ref().map_or(&[][..], |(_, _, i)| i);
                let prefix = if at {
                    format!("{before}@")
                } else {
                    format!("{before}#{}:", group.kind())
                };
                (t(group.label()), group_rows(group, items, filter, &prefix))
            }
        })
    }

    pub(super) fn composer(
        &mut self,
        ui: &mut Ui,
        chat: &mut Chat,
        place: &super::Place,
        view: &mut View,
        mut focus: bool,
    ) {
        let project = place.project;
        let id = composer_id(chat.id);
        self.inputs.push(id);
        self.queue(ui, chat);
        self.dictated(ui);
        let running = chat.conversation.running;
        let focused = ui.memory(|m| m.has_focus(id));
        self.paste_image(ui, chat, view, focused);

        if view.list.seen != view.input {
            view.list.seen.clone_from(&view.input);
            view.list.selected = 0;
        }
        if !view.input.is_empty() {
            view.list.button = false;
        }
        let shown = if view.list.button { "/" } else { &view.input };
        let listed = (view.list.dismissed.as_deref() != Some(view.input.as_str()))
            .then(|| Self::rows(chat, project, &mut view.list, shown))
            .flatten();
        let rows = listed.as_ref().map_or(0, |(_, rows)| rows.len());

        view.recall.typed(&view.input);
        // ↑ y ↓ recorren lo enviado antes, pero solo desde la primera y la última línea: en medio
        // de un texto largo siguen moviendo el cursor.
        let (on_first, on_last) = egui::TextEdit::load_state(ui.ctx(), id)
            .and_then(|state| state.cursor.char_range())
            .map_or((true, true), |range| {
                let at = range.primary.index.0;
                let before = view.input.chars().take(at).any(|c| c == '\n');
                let after = view.input.chars().skip(at).any(|c| c == '\n');
                (!before, !after)
            });
        let mut recalled = None;
        let mut send = false;
        let mut chosen = None;
        let suggestion = (!running && view.input.is_empty() && rows == 0)
            .then(|| chat.conversation.suggestion.clone())
            .flatten();
        let mut accepted = false;
        // Antes del campo: Enter envía (o elige de la lista), Mayús+Tab cambia de modo y Esc cierra
        // la lista o detiene.
        if focused {
            let popup = Popup::is_any_open(ui.ctx());
            ui.input_mut(|i| {
                if rows > 0 {
                    if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        view.list.selected = (view.list.selected + 1) % rows;
                    }
                    if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        view.list.selected = (view.list.selected + rows - 1) % rows;
                    }
                    if i.consume_key(Modifiers::NONE, Key::Tab)
                        || (i.modifiers.is_none() && i.consume_key(Modifiers::NONE, Key::Enter))
                    {
                        chosen = Some(view.list.selected);
                    }
                    if i.consume_key(Modifiers::NONE, Key::Escape) {
                        view.list.dismissed = Some(view.input.clone());
                    }
                }
                if rows == 0 && !popup {
                    let sent = || {
                        let texts = chat
                            .conversation
                            .messages
                            .iter()
                            .filter(|m| m.role == Role::User)
                            .map(|m| m.text.as_str());
                        recall::sent(texts)
                    };
                    if on_first && i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        recalled = view.recall.older(&view.input, &sent());
                    } else if view.recall.browsing()
                        && on_last
                        && i.consume_key(Modifiers::NONE, Key::ArrowDown)
                    {
                        recalled = view.recall.newer(&sent());
                    }
                }
                if i.modifiers.is_none() && i.consume_key(Modifiers::NONE, Key::Enter) {
                    send = true;
                }
                if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                    chat.mode = chat.mode.next();
                }
                // Después de Mayús+Tab: sin modificadores también la aceptaría.
                if suggestion.is_some() {
                    accepted = i.consume_key(Modifiers::NONE, Key::Tab);
                }
                if running && !popup && i.consume_key(Modifiers::NONE, Key::Escape) {
                    chat.stop();
                }
            });
        }

        if let Some(text) = recalled {
            let end = egui::text::CCursor::new(egui::text::CharIndex(text.chars().count()));
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
            view.input = text;
            // Lo que se trajo es lo «mostrado»: solo cambiarlo a mano corta el recorrido.
        }

        if accepted && let Some(text) = chat.conversation.suggestion.take() {
            let end = egui::text::CCursor::new(egui::text::CharIndex(text.chars().count()));
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
            view.input = text;
        }

        let border = ACCENT.get().gamma_multiply(if focused { 0.6 } else { 0.4 });
        let outer = Frame::NONE
            .fill(PANEL.get())
            .stroke(Stroke::new(1.0, border))
            .corner_radius(12.0)
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                view.snippet = open_file(ui, place, &mut view.dropped, &mut view.dropped_file);
                attached(ui, chat, &mut view.sizes);
                let hint = match &chat.conversation.suggestion {
                    _ if running => t("chat.queuePlaceholder").to_owned(),
                    Some(next) => format!("{next}   · Tab"),
                    None => t("chat.placeholder").to_owned(),
                };
                // Hasta 3 líneas; si el texto pasa, scroll.
                let three_lines = ui.text_style_height(&egui::TextStyle::Body) * 3.0;
                // El micrófono va a la derecha del campo, arriba.
                let field = ui
                    .horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let width = (ui.available_width() - 26.0).max(40.0);
                        let field = ui
                            .allocate_ui(vec2(width, 0.0), |ui| {
                                ScrollArea::vertical()
                                    .id_salt("chat-input-scroll")
                                    .max_height(three_lines)
                                    .show(ui, |ui| {
                                        let escape = running || rows > 0;
                                        let mut layouter =
                                            |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                                                let font =
                                                    egui::TextStyle::Body.resolve(ui.style());
                                                let job =
                                                    message::marked(text.as_str(), font, wrap);
                                                ui.painter().layout_job(job)
                                            };
                                        ui.add(
                                            egui::TextEdit::multiline(&mut view.input)
                                                .layouter(&mut layouter)
                                                .id(id)
                                                .frame(Frame::NONE)
                                                .hint_text(RichText::new(hint).color(MUTED.get()))
                                                .desired_width(f32::INFINITY)
                                                .desired_rows(1)
                                                .min_size(vec2(0.0, 22.0))
                                                .align(egui::Align2::LEFT_CENTER)
                                                .event_filter(EventFilter {
                                                    tab: true,
                                                    horizontal_arrows: true,
                                                    vertical_arrows: true,
                                                    escape,
                                                }),
                                        )
                                    })
                                    .inner
                            })
                            .inner;
                        self.mic(ui, chat.id);
                        field
                    })
                    .inner;
                ui.add_space(1.0);
                // Una línea separa la caja de la fila de botones.
                divider(ui);
                ui.add_space(1.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    self.plus(ui, chat, view, &mut focus);
                    let free = view.input.is_empty();
                    let rect = ui.available_rect_before_wrap();
                    // Mismo color que «+»: apagado, y claro al pasar el ratón.
                    let hovered =
                        ui.rect_contains_pointer(Rect::from_min_size(rect.min, vec2(22.0, 22.0)));
                    let tone = if free && hovered {
                        TEXT.get()
                    } else {
                        MUTED.get()
                    };
                    let slash =
                        egui::Button::new(RichText::new("/").size(12.0).color(tone)).frame(false);
                    let slash = ui
                        .add_enabled_ui(free, |ui| ui.add_sized(vec2(22.0, 22.0), slash))
                        .inner
                        .on_hover_text(t("chat.commands"));
                    // Un cuadrado rodea la barra.
                    ui.painter().rect_stroke(
                        // Del tamaño del icono de «+»: 16 px dentro de la celda de 22.
                        slash.rect.shrink(3.0),
                        3.0,
                        Stroke::new(1.0, tone),
                        egui::StrokeKind::Inside,
                    );
                    if slash.clicked() {
                        view.list.button = true;
                        view.list.dismissed = None;
                        focus = true;
                    }
                    ui.add_space(4.0);
                    spent(ui, chat);
                    model_picker(ui, chat, view);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ready = !view.input.trim().is_empty()
                            || !chat.attached.is_empty()
                            || view.snippet.is_some();
                        if running && view.input.trim().is_empty() {
                            let stop = egui::include_image!("../../../../assets/menu/stop.svg");
                            if send_button(ui, stop, t("chat.stop"), true) {
                                chat.stop();
                            }
                        } else {
                            let arrow =
                                egui::include_image!("../../../../assets/menu/arrow_up.svg");
                            let tip = t(if running {
                                "chat.queueTip"
                            } else {
                                "chat.send"
                            });
                            send |= send_button(ui, arrow, tip, ready);
                        }
                        self.lang(ui);
                        mode_picker(ui, chat);
                    });
                });
                field
            });
        let field = outer.inner;

        if let Some((title, list)) = &listed {
            let picked = suggestions(&outer.response, title, list, view.list.selected, chat);
            chosen = chosen.or(picked);
            if let Some(row) = chosen.and_then(|at| list.get(at)) {
                // La lista se vuelve a armar con lo que haya ahora.
                view.list.items = None;
                view.list.groups = None;
                view.input.clone_from(&row.result);
                // El cursor, al final de lo elegido.
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                    let end = egui::text::CCursor::new(view.input.chars().count());
                    let range = egui::text::CCursorRange::one(end);
                    state.cursor.set_char_range(Some(range));
                    state.store(ui.ctx(), id);
                }
                focus = true;
                // «/mcp» no necesita nada más: se abre al elegirlo, sin enviarlo.
                if view.input == "/mcp " {
                    view.input.clear();
                    view.recall.reset();
                    // Si se abrió con el botón «/», que no vuelva a mostrar la lista.
                    view.list.button = false;
                    view.mcp = Some(picker::Pick::default());
                    chat.mcp_request("list", None);
                }
            }
        }
        // Pedirlo teniéndolo borraría el filtro de teclas.
        if focus && !field.has_focus() {
            field.request_focus();
        }
        if send {
            self.submit(chat, view);
            if !field.has_focus() {
                field.request_focus();
            }
        }
        models(ui, chat, view);
        mcp(ui, chat, view);
    }

    /// Las frases que el dictado ya pasó a texto van a la caja de la conversación que dictaba.
    fn dictated(&mut self, ui: &Ui) {
        if !self.dictation.active() {
            return;
        }
        for event in self.dictation.poll(voice::language()) {
            match event {
                Dictated::Text(text) => {
                    let input = &mut self.views.entry(self.dictating).or_default().input;
                    if !input.is_empty() && !input.ends_with(char::is_whitespace) {
                        input.push(' ');
                    }
                    input.push_str(&text);
                }
                Dictated::Error(message) => self
                    .events
                    .push(Event::Error(tv("chat.micError", &[("message", &message)]))),
            }
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(150));
    }

    /// El idioma del dictado y el micrófono: rojo al escuchar, de acento mientras pasa la voz a texto.
    fn mic(&mut self, ui: &mut Ui, chat: u64) {
        let recording = self.dictation.recording();
        let busy = self.dictation.busy() > 0;
        let percent = self.dictation.percent.filter(|_| recording || busy);
        let tip = match percent {
            Some(n) => tv("chat.micDownloading", &[("n", &n.to_string())]),
            None if recording => t("chat.micStop").to_owned(),
            None if busy => t("chat.micTranscribing").to_owned(),
            None => t("chat.mic").to_owned(),
        };
        let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
        let color = if recording {
            DANGER.get()
        } else if busy {
            ACCENT.get()
        } else if response.hovered() {
            TEXT.get()
        } else {
            MUTED.get()
        };
        if recording {
            ui.painter()
                .rect_filled(rect, 6.0, color.gamma_multiply(0.2));
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 6.0, overlay(18));
        }
        match percent {
            Some(n) => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{n}%"),
                    egui::FontId::proportional(9.0),
                    color,
                );
            }
            None => tinted(
                egui::include_image!("../../../../assets/menu/mic.svg"),
                15.0,
                color,
            )
            .paint_at(ui, Rect::from_center_size(rect.center(), vec2(15.0, 15.0))),
        }
        if response.on_hover_text(tip).clicked() {
            if recording {
                self.dictation.stop(voice::language());
            } else {
                let ctx = ui.ctx().clone();
                let wake: crate::functions::editor::lsp::Wake =
                    std::sync::Arc::new(move || ctx.request_repaint());
                self.dictating = chat;
                if let Err(message) = self.dictation.start(&wake) {
                    self.events
                        .push(Event::Error(tv("chat.micError", &[("message", &message)])));
                }
            }
        }
    }

    /// El idioma del dictado, en la fila de botones.
    fn lang(&mut self, ui: &mut Ui) {
        let lang = egui::Button::new(
            RichText::new(voice::language().to_uppercase())
                .size(10.0)
                .strong()
                .color(MUTED.get()),
        )
        .frame(false)
        .min_size(vec2(22.0, 22.0));
        if ui.add(lang).on_hover_text(t("chat.micLang")).clicked() {
            voice::next_language();
        }
    }

    fn submit(&mut self, chat: &mut Chat, view: &mut View) {
        let text = view.input.trim();
        // «/btw» (solo Claude) va aparte: se puede aunque esté respondiendo.
        if chat.conversation.agent == Agent::Claude
            && let Some(question) = aside_question(text)
        {
            chat.ask_aside(question);
            chat.aside_open = true;
            self.focus_aside = true;
            view.input.clear();
            view.recall.reset();
            return;
        }
        match text {
            "/models" if chat.conversation.agent == Agent::OpenCode => {
                view.models = Some(picker::Pick::default());
            }
            "/usage" => chat.show_usage(),
            "/mcp" => {
                view.mcp = Some(picker::Pick::default());
                chat.mcp_request("list", None);
            }
            "/clear" => chat.clear(),
            "/new" => chat.new_session(chat.conversation.agent),
            // Respondiendo, las imágenes no se pueden dejar en espera.
            _ if chat.conversation.running && !chat.attached.is_empty() => return,
            "" if chat.attached.is_empty() && view.snippet.is_none() => return,
            _ => {
                // Un comando «/…» va solo: añadirle el archivo lo tomaría como argumento.
                chat.snippet = view.snippet.take().filter(|_| !text.starts_with('/'));
                chat.send(text);
            }
        }
        view.input.clear();
        view.recall.reset();
    }

    /// El «+»: subir imágenes, añadir un archivo como contexto o buscar en la web.
    fn plus(&mut self, ui: &mut Ui, chat: &mut Chat, view: &mut View, focus: &mut bool) {
        let add = egui::include_image!("../../../../assets/menu/add.svg");
        let button = icon_button(ui, add, t("chat.attach"));
        let (mut upload, mut context, mut browse) = (false, false, false);
        above(&button, 220.0, |ui| {
            let icon = egui::include_image!("../../../../assets/menu/upload.svg");
            upload = menu::icon_item(ui, icon, t("chat.upload")).clicked();
            let icon = egui::include_image!("../../../../assets/menu/description.svg");
            context = menu::icon_item(ui, icon, t("chat.addContext")).clicked();
            let icon = egui::include_image!("../../../../assets/menu/language.svg");
            browse = menu::icon_item(ui, icon, t("chat.browseWeb")).clicked();
        });
        if upload {
            let chosen = rfd::FileDialog::new()
                .add_filter("PNG, JPEG, GIF, WebP", &images::EXTENSIONS)
                .pick_files()
                .unwrap_or_default();
            self.add_images(chat, chosen);
        }
        if context {
            if !view.input.is_empty() && !view.input.ends_with(char::is_whitespace) {
                view.input.push(' ');
            }
            view.input.push('@');
            view.list.dismissed = None;
        }
        if browse && view.input.is_empty() {
            view.input = t("chat.browsePrefix").to_owned();
        }
        *focus |= context || browse;
    }

    pub(super) fn add_images(&mut self, chat: &mut Chat, chosen: Vec<PathBuf>) {
        if !images::attach(&mut chat.attached, chosen) {
            let text = t("chat.imageRejected").to_owned();
            self.events.push(Event::Error(text));
        }
    }

    /// Una imagen pegada con la caja activa: se guarda en otro hilo y, al estar, se adjunta.
    fn paste_image(&mut self, ui: &Ui, chat: &mut Chat, view: &mut View, focused: bool) {
        if focused {
            let image = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::PasteImage(image) => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = image
                && let Some(dir) = images::pasted_dir()
            {
                let (send, receive) = channel();
                let wake = ui.ctx().clone();
                std::thread::spawn(move || {
                    let rgba = image
                        .pixels()
                        .iter()
                        .flat_map(|p| p.to_srgba_unmultiplied())
                        .collect();
                    let [width, height] = image.resolution();
                    let _ = send.send(images::save_pasted(&dir, width, height, rgba));
                    wake.request_repaint();
                });
                view.pasting = Some(receive);
            }
        }
        let Some(saved) = view.pasting.as_ref().and_then(|r| r.try_recv().ok()) else {
            return;
        };
        view.pasting = None;
        match saved {
            Ok(file) => self.add_images(chat, vec![file]),
            Err(e) => self.events.push(Event::Error(e)),
        }
    }

    fn queue(&mut self, ui: &mut Ui, chat: &mut Chat) {
        let mut remove = None;
        for (i, text) in chat.queued().iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text(t("chat.queueCancel"))
                    .clicked()
                {
                    remove = Some(i);
                }
                let line = format!("{} {}", t("chat.queued"), text.replace('\n', " "));
                let line = RichText::new(line).size(11.0).color(MUTED.get());
                ui.add(egui::Label::new(line).truncate())
                    .on_hover_text(t("chat.queueTip"));
            });
        }
        if let Some(i) = remove {
            chat.unqueue(i);
        }
    }
}

/// El archivo abierto en el editor, como las imágenes: icono y nombre.
fn open_file(
    ui: &mut Ui,
    place: &super::Place,
    dropped: &mut Option<(usize, usize)>,
    dropped_file: &mut Option<PathBuf>,
) -> Option<(PathBuf, Option<(usize, usize)>)> {
    let path = place.file?;
    // Con líneas seleccionadas, el chip dice cuántas; la × lo oculta hasta otra selección.
    let selected = place.selected.filter(|(_, range)| *dropped != Some(*range));
    if selected.is_none() {
        *dropped = None;
        // Quitado el archivo, no vuelve hasta que se mire otro.
        if dropped_file.as_deref() == Some(path) {
            return None;
        }
        *dropped_file = None;
    }
    Frame::NONE
        .fill(overlay(13))
        .stroke(Stroke::new(1.0, LINE.get()))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(
                    egui::Image::new(egui::include_image!("../../../../assets/menu/code.svg"))
                        .tint(MUTED.get())
                        .fit_to_exact_size(vec2(12.0, 12.0)),
                );
                if let Some(((first, last), range)) = selected {
                    let lines = last - first + 1;
                    let text = tv("chat.linesSelected", &[("n", &lines.to_string())]);
                    ui.label(RichText::new(text).size(11.0).color(TEXT.get()));
                    let close =
                        egui::Button::new(RichText::new("×").color(MUTED.get())).frame(false);
                    if ui
                        .add(close)
                        .on_hover_text(t("chat.dropSelection"))
                        .clicked()
                    {
                        *dropped = Some(range);
                    }
                } else {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.label(RichText::new(name).size(11.0).color(TEXT.get()));
                    let close =
                        egui::Button::new(RichText::new("×").color(MUTED.get())).frame(false);
                    if ui.add(close).on_hover_text(t("chat.dropFile")).clicked() {
                        *dropped_file = Some(path.to_owned());
                    }
                }
            })
            .response
            .on_hover_text(path.display().to_string());
        });
    ui.add_space(4.0);
    divider(ui);
    ui.add_space(4.0);
    Some((path.to_owned(), selected.map(|(lines, _)| lines)))
}

/// Las imágenes que irán con el mensaje: miniatura, nombre y tamaño.
fn attached(ui: &mut Ui, chat: &mut Chat, sizes: &mut HashMap<PathBuf, String>) {
    sizes.retain(|path, _| chat.attached.contains(path));
    if chat.attached.is_empty() {
        return;
    }
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        for (i, path) in chat.attached.iter().enumerate() {
            // Solo se lee la cabecera, y una vez.
            let size = sizes.entry(path.clone()).or_insert_with(|| {
                image::image_dimensions(path)
                    .map_or_else(|_| String::new(), |(w, h)| format!("{w}×{h}"))
            });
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
                                .fit_to_exact_size(vec2(18.0, 14.0))
                                .corner_radius(2.0),
                        );
                        image_preview::on_click(thumb, path);
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let name = ui.label(RichText::new(name).size(11.0).color(TEXT.get()));
                        image_preview::on_click(name, path);
                        ui.label(RichText::new(size.as_str()).size(10.5).color(MUTED.get()));
                        let close =
                            egui::Button::new(RichText::new("×").color(MUTED.get())).frame(false);
                        if ui
                            .add(close)
                            .on_hover_text(t("chat.dropSelection"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                });
        }
    });
    if let Some(i) = remove {
        chat.attached.remove(i);
    }
    // Una línea separa lo adjunto de lo que se escribe.
    ui.add_space(4.0);
    divider(ui);
    ui.add_space(4.0);
}

/// Una línea fina de lado a lado.
fn divider(ui: &mut Ui) {
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        line.x_range(),
        line.center().y,
        Stroke::new(1.0, LINE.get()),
    );
}

/// La lista de «/» y «@», encima de la caja. Devuelve la fila pulsada.
fn suggestions(
    anchor: &Response,
    title: &str,
    rows: &[Row],
    selected: usize,
    chat: &mut Chat,
) -> Option<usize> {
    let loading = rows.is_empty() && chat.commands().is_none();
    let mut picked = None;
    Popup::from_response(anchor)
        .id(anchor.id.with("suggestions"))
        .align(RectAlign::TOP_START)
        .gap(6.0)
        .open(true)
        .info(egui::UiStackInfo::new(UiKind::Menu))
        .show(|ui| {
            ui.set_width(anchor.rect.width() - 14.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            header(ui, title);
            if rows.is_empty() {
                let text = t(if loading {
                    "chat.loadingModels"
                } else {
                    "chat.noCommands"
                });
                header(ui, text);
                return;
            }
            // El teclado ya consumió las flechas: se nota que cambió la elegida comparándola.
            let memory = anchor.id.with("suggestions-selected");
            let last = ui.data(|d| d.get_temp::<usize>(memory));
            ui.data_mut(|d| d.insert_temp(memory, selected));
            let moved = last != Some(selected);
            ScrollArea::vertical()
                .min_scrolled_height(300.0)
                .max_height(360.0)
                .show(ui, |ui| {
                    for (at, row) in rows.iter().enumerate() {
                        let response =
                            two_lines(ui, None, &row.label, &row.detail, at == selected, false);
                        if at == selected && moved {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            picked = Some(at);
                        }
                    }
                });
        });
    picked
}

/// El modelo (y su esfuerzo), en una píldora que abre el diálogo.
fn model_picker(ui: &mut Ui, chat: &mut Chat, view: &mut View) {
    chat.models();
    let current = chat.model().cloned();
    let effort = chat.effort();
    let name = current
        .as_ref()
        .map_or("…", |m| m.name.as_str())
        .replace(" (recommended)", "");
    let label = match &effort {
        Some(effort) => format!("{name}  {}", effort_label(effort)),
        None => name,
    };
    let pill = egui::Button::new(RichText::new(label).size(11.0).color(TEXT.get()))
        .fill(overlay(15))
        .corner_radius(11.0);
    let button = ui.add(pill).on_hover_text(t("chat.mode"));
    if button.clicked() {
        view.models = Some(picker::Pick::default());
    }
}

/// El nivel más cercano a `x` en una barra de `count` niveles que va de `left` a `right`.
fn level(x: f32, left: f32, right: f32, count: usize) -> usize {
    let last = count.saturating_sub(1);
    let part = ((x - left) / (right - left).max(1.0)).clamp(0.0, 1.0);
    (part * last as f32).round() as usize
}

fn effort_label(effort: &str) -> String {
    if effort == "xhigh" {
        return "XHigh".to_owned();
    }
    let mut letters = effort.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// «Esfuerzo (Medium)» y, a la derecha, un punto por nivel con el elegido grande: se pulsa o se
/// arrastra. Devuelve el nivel cuando cambia.
fn effort_row(ui: &mut Ui, effort: &str, selected: usize, count: usize) -> Option<usize> {
    const STEP: f32 = 15.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, overlay(13));
    let name = ui.painter().text(
        pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        t("chat.effort"),
        egui::FontId::proportional(12.0),
        TEXT.get(),
    );
    ui.painter().text(
        pos2(name.right() + 5.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("({})", effort_label(effort)),
        egui::FontId::proportional(12.0),
        MUTED.get(),
    );
    let right = rect.right() - 16.0;
    let left = right - STEP * count.saturating_sub(1) as f32;
    let area = Rect::from_min_max(
        pos2(left - 10.0, rect.top()),
        pos2(right + 10.0, rect.bottom()),
    );
    let response = ui
        .interact(area, ui.scope_id().with("effort"), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    for i in 0..count {
        let center = pos2(left + STEP * i as f32, rect.center().y);
        if i == selected {
            ui.painter()
                .circle_filled(center, 6.5, TEXT.get().gamma_multiply(0.75));
        } else {
            ui.painter()
                .circle_filled(center, 2.0, MUTED.get().gamma_multiply(0.7));
        }
    }
    let pointer = response
        .interact_pointer_pos()
        .filter(|_| response.clicked() || response.dragged())?;
    Some(level(pointer.x, left, right, count)).filter(|&picked| picked != selected)
}

/// El modo de permisos, con la lista de los cinco.
fn mode_picker(ui: &mut Ui, chat: &mut Chat) {
    let mode = chat.mode;
    let image = tinted(mode_icon(mode), 13.0, MUTED.get());
    let text = RichText::new(t(mode.keys().0))
        .size(11.0)
        .color(MUTED.get());
    let button = ui
        .add(egui::Button::image_and_text(image, text).frame(false))
        .on_hover_text(t("chat.modes"));
    Popup::menu(&button)
        .align(RectAlign::TOP_END)
        .gap(6.0)
        .info(egui::UiStackInfo::new(UiKind::Menu))
        .show(|ui| {
            ui.set_width(360.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let title = format!("{} · ⇧+Tab {}", t("chat.modes"), t("chat.mode.switch"));
            header(ui, &title);
            for one in MODES {
                let (name, detail) = one.keys();
                let checked = one == chat.mode;
                let row = two_lines(
                    ui,
                    Some(mode_icon(one)),
                    t(name),
                    t(detail),
                    checked,
                    checked,
                );
                if row.on_hover_text(t(detail)).clicked() {
                    chat.mode = one;
                }
            }
        });
}

#[cfg(test)]
#[path = "../../../../tests/widgets/features/chat/composer.rs"]
mod tests;
