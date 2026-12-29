//! La columna de chats: las conversaciones abiertas y el historial en una sola lista y, abajo,
//! «Personalización» y los ajustes.

use std::path::Path;

use eframe::egui::{
    self, Align2, FontId, Frame, Id, ImageSource, Margin, Rect, ScrollArea, Sense, Ui, pos2, vec2,
};

use super::composer::icon_button;
use super::customize::Item;
use super::{ChatPanel, Event};
use crate::functions::chat::{Agent, Chat};
use crate::i18n::t;
use crate::ui::glyphs::{chevron, typing_dots};
use crate::ui::input;
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT, overlay};
use crate::widgets::features::agents::icon;
use crate::widgets::features::usage;

const ROW: f32 = 26.0;
/// Cuántas se ven en «Recientes» antes de «Ver todo».
const RECENT: usize = 8;

/// Una fila de la columna: icono, nombre y, a la derecha, un número.
pub(super) fn row(
    ui: &mut Ui,
    icon: ImageSource<'static>,
    label: &str,
    count: Option<usize>,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let hot = selected || response.hovered();
    if hot {
        ui.painter().rect_filled(rect, 8.0, ACCENT_BG.get());
    }
    let color = if hot { TEXT.get() } else { MUTED.get() };
    let at = Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(14.0, 14.0));
    egui::Image::new(icon).tint(color).paint_at(ui, at);
    let mut right = rect.right() - 8.0;
    if let Some(count) = count.filter(|&n| n > 0) {
        let drawn = ui.painter().text(
            pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            count,
            FontId::proportional(11.0),
            MUTED.get(),
        );
        right = drawn.left() - 6.0;
    }
    let clip = Rect::from_min_max(rect.min, pos2(right, rect.bottom()));
    ui.painter_at(clip).text(
        pos2(rect.left() + 29.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        color,
    );
    response
}

/// Una tecla del atajo, como una ficha pequeña.
fn keycap(painter: &egui::Painter, right: f32, y: f32, text: &str) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(10.0), MUTED.get());
    let size = vec2(galley.size().x + 10.0, 17.0);
    let rect = Rect::from_min_size(pos2(right - size.x, y - size.y / 2.0), size);
    painter.rect(
        rect,
        4.0,
        overlay(8),
        egui::Stroke::new(1.0, overlay(22)),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        pos2(rect.left() + 5.0, y - galley.size().y / 2.0),
        galley,
        MUTED.get(),
    );
    rect.left()
}

/// «Nueva sesión»: una fila como las demás, con un «+», el atajo a la derecha y la flecha que
/// despliega los agentes. Devuelve (la parte principal, la flecha).
fn new_session_button(ui: &mut Ui, label: &str) -> (egui::Response, egui::Response) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW + 2.0), Sense::hover());
    let (main, more) = rect.split_left_right_at_x(rect.right() - 26.0);
    let main_response = ui.interact(main, Id::unique("chat-new-main"), Sense::click());
    let more_response = ui.interact(more, Id::unique("chat-new-more"), Sense::click());
    let painter = ui.painter();
    // Cada mitad se resalta por su cuenta; por donde se tocan, el resalte va recto.
    let left = egui::CornerRadius {
        nw: 8,
        sw: 8,
        ne: 0,
        se: 0,
    };
    let right = egui::CornerRadius {
        nw: 0,
        sw: 0,
        ne: 8,
        se: 8,
    };
    if main_response.hovered() {
        painter.rect_filled(main, left, ACCENT_BG.get());
    }
    if more_response.hovered() {
        painter.rect_filled(more, right, ACCENT_BG.get());
    }
    // El borde, que se marca al pasar el ratón por cualquiera de las dos partes.
    let hot = main_response.hovered() || more_response.hovered();
    let edge = if hot { ACCENT.get() } else { overlay(30) };
    painter.rect_stroke(
        rect,
        8.0,
        egui::Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let color = if main_response.hovered() {
        TEXT.get()
    } else {
        TEXT.get().gamma_multiply(0.85)
    };
    let y = main.center().y;
    let plus = pos2(main.left() + 15.0, y);
    let stroke = egui::Stroke::new(1.4, color);
    painter.line_segment([plus + vec2(-4.5, 0.0), plus + vec2(4.5, 0.0)], stroke);
    painter.line_segment([plus + vec2(0.0, -4.5), plus + vec2(0.0, 4.5)], stroke);
    // El atajo, si cabe junto al nombre.
    let mut right_edge = main.right() - 6.0;
    let name = painter.layout_no_wrap(label.to_owned(), FontId::proportional(12.0), color);
    let keys_width = 92.0;
    if main.width() > 29.0 + name.size().x + keys_width {
        for key in ["N", "+", "Ctrl"].iter() {
            right_edge = keycap(painter, right_edge, y, key) - 3.0;
        }
    }
    painter
        .with_clip_rect(Rect::from_min_max(
            main.min,
            pos2(right_edge, main.bottom()),
        ))
        .text(
            pos2(main.left() + 29.0, y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            color,
        );
    let arrow = if more_response.hovered() {
        TEXT.get()
    } else {
        MUTED.get()
    };
    chevron(painter, more.center(), true, arrow);
    (main_response, more_response)
}

/// Lo que se puede pedir sobre una conversación abierta.
#[derive(Clone, Copy)]
enum OpenPick {
    Switch,
    Close,
    Pin,
    Finish,
}

/// Lo que hace falta para dibujarla: identificador, nombre, agente, si responde y si está fijada.
type OpenTab = (u64, String, Agent, bool, Option<bool>);

/// Una conversación abierta.
/// Devuelve lo que se haya pedido. `pinned` es `None` si aún no tiene sesión que fijar o terminar.
fn open_row(
    ui: &mut Ui,
    agent: Agent,
    title: &str,
    active: bool,
    busy: bool,
    pinned: Option<bool>,
) -> Option<OpenPick> {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let hot = ui.rect_contains_pointer(rect);
    if active || hot {
        let fill = if active { ACCENT_BG.get() } else { overlay(10) };
        ui.painter().rect_filled(rect, 8.0, fill);
    }
    let at = Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(12.0, 12.0));
    if busy {
        typing_dots(ui, at.center(), ACCENT.get());
    } else {
        let logo = Rect::from_center_size(at.center(), vec2(13.0, 13.0));
        icon::paint(ui, logo, agent.name(), agent.command());
    }
    let close =
        Rect::from_center_size(pos2(rect.right() - 13.0, rect.center().y), vec2(18.0, 18.0));
    let button = ui.interact(close, response.id.with("close"), Sense::click());
    if active || hot {
        if button.hovered() {
            ui.painter().rect_filled(close, 4.0, overlay(25));
        }
        egui::Image::new(egui::include_image!("../../../../assets/menu/close.svg"))
            .tint(MUTED.get())
            .paint_at(ui, Rect::from_center_size(close.center(), vec2(11.0, 11.0)));
    }
    let clip = Rect::from_min_max(rect.min, pos2(close.left() - 4.0, rect.bottom()));
    ui.painter_at(clip).text(
        pos2(rect.left() + 29.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0),
        if active { TEXT.get() } else { MUTED.get() },
    );
    let closed = button.on_hover_text(t("chat.closeTab")).clicked();
    let mut pick = None;
    if let Some(pinned) = pinned {
        response.context_menu(|ui| {
            ui.set_width(170.0);
            let pin = if pinned { "us.unpin" } else { "us.pin" };
            for (label, chosen) in [(pin, OpenPick::Pin), ("us.markDone", OpenPick::Finish)] {
                if crate::widgets::layout::menu::item(ui, t(label), None, true).clicked() {
                    pick = Some(chosen);
                    ui.close();
                }
            }
        });
    }
    if closed {
        return Some(OpenPick::Close);
    }
    if response.on_hover_text(title).clicked() {
        return Some(OpenPick::Switch);
    }
    pick
}

/// La cabecera plegable de un grupo: el nombre y, pegada, la flecha.
fn group_header(ui: &mut Ui, label: &str, folded: &mut bool) -> Rect {
    ui.add_space(6.0);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let color = if response.hovered() {
        TEXT.get()
    } else {
        MUTED.get()
    };
    let title = ui.painter().text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.5),
        color,
    );
    chevron(
        ui.painter(),
        pos2(title.right() + 12.0, rect.center().y),
        !*folded,
        color,
    );
    if response.clicked() {
        *folded = !*folded;
    }
    rect
}

/// El «+» de la cabecera de «Recientes», para abrir un chat nuevo.
fn add_button(ui: &mut Ui, header: Rect) -> bool {
    let plus = Rect::from_center_size(
        pos2(header.right() - 16.0, header.center().y),
        vec2(22.0, 22.0),
    );
    let add = ui.interact(plus, Id::unique("chats-add"), Sense::click());
    let tint = if add.hovered() {
        ui.painter().rect_filled(plus, 6.0, overlay(18));
        TEXT.get()
    } else {
        MUTED.get()
    };
    egui::Image::new(egui::include_image!("../../../../assets/menu/add.svg"))
        .tint(tint)
        .paint_at(ui, Rect::from_center_size(plus.center(), vec2(14.0, 14.0)));
    add.clicked()
}

/// «Ver todo» o «Ver menos», al final de «Recientes».
fn more_row(ui: &mut Ui, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let color = if response.hovered() {
        ui.painter().rect_filled(rect, 8.0, overlay(8));
        TEXT.get()
    } else {
        MUTED.get()
    };
    ui.painter().text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        color,
    );
    response.clicked()
}

impl ChatPanel {
    /// La cabecera «Sesiones» con sus iconos: filtrar a las abiertas, buscar y el menú «⋯».
    fn sessions_header(&mut self, ui: &mut Ui, clearable: bool, open: &[String]) {
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        ui.painter().text(
            pos2(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            t("hub.sessions"),
            FontId::proportional(11.5),
            TEXT.get().gamma_multiply(0.75),
        );
        let mut tools = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(vec2(2.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        tools.spacing_mut().item_spacing.x = 2.0;
        let more = icon_button(
            &mut tools,
            egui::include_image!("../../../../assets/menu/more_horiz.svg"),
            t("hub.sessionsMore"),
        );
        let mut clear = false;
        egui::Popup::menu(&more)
            .align(egui::RectAlign::BOTTOM_END)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                ui.set_width(170.0);
                clear = crate::widgets::layout::menu::item(ui, t("us.clear"), None, clearable)
                    .clicked();
            });
        if clear {
            self.history.clear(open);
        }
        let search = icon_button(
            &mut tools,
            egui::include_image!("../../../../assets/menu/search.svg"),
            t("hub.searchChats"),
        );
        if search.clicked() {
            self.search = match self.search {
                Some(_) => None,
                None => Some(String::new()),
            };
        }
        let filter = icon_button(
            &mut tools,
            egui::include_image!("../../../../assets/menu/filter_list.svg"),
            t(if self.only_open {
                "hub.showSaved"
            } else {
                "hub.onlyOpen"
            }),
        );
        if filter.clicked() {
            self.only_open = !self.only_open;
        }
    }

    /// El grupo «Listo»: las sesiones que se dieron por terminadas. Un clic lo pliega o despliega.
    fn done_group(&mut self, ui: &mut Ui, count: usize) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(rect, 8.0, overlay(8));
        }
        let y = rect.center().y;
        chevron(
            ui.painter(),
            pos2(rect.left() + 14.0, y),
            self.done_open,
            MUTED.get(),
        );
        let icon = egui::include_image!("../../../../assets/menu/inventory_2.svg");
        egui::Image::new(icon).tint(MUTED.get()).paint_at(
            ui,
            Rect::from_center_size(pos2(rect.left() + 36.0, y), vec2(13.0, 13.0)),
        );
        let title = ui.painter().text(
            pos2(rect.left() + 50.0, y),
            Align2::LEFT_CENTER,
            t("hub.done"),
            FontId::proportional(12.0),
            TEXT.get(),
        );
        ui.painter().text(
            pos2(title.right() + 8.0, y),
            Align2::LEFT_CENTER,
            count,
            FontId::proportional(11.0),
            MUTED.get(),
        );
        if response.clicked() {
            self.done_open = !self.done_open;
        }
    }

    /// La columna de chats. `settings` dibuja la fila de Configuración.
    pub fn sessions(
        &mut self,
        ui: &mut Ui,
        chat: &mut Chat,
        project: &Path,
        settings: impl FnOnce(&mut Ui),
    ) {
        self.history.refresh(ui.ctx(), Some(project));
        let mut events = Vec::new();
        Frame::NONE
            .inner_margin(Margin::symmetric(6, 8))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing.y = 1.0;
                let (new, more) = new_session_button(ui, t("hub.newSession"));
                // El botón empieza con el agente actual; con la flecha se elige otro.
                let shortcut =
                    ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N));
                let mut picked = (new.clicked() || shortcut).then_some(chat.conversation.agent);
                egui::Popup::menu(&more.on_hover_text(t("chat.chooseAgent")))
                    .align(egui::RectAlign::BOTTOM_END)
                    .gap(4.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                    .info(egui::UiStackInfo::new(egui::UiKind::Menu))
                    .show(|ui| picked = super::agent_list(ui, chat.conversation.agent));
                if let Some(agent) = picked {
                    self.new_session(chat, agent);
                }
                let clock = egui::include_image!("../../../../assets/menu/schedule.svg");
                if row(ui, clock, t("hub.automations"), None, false).clicked() {
                    self.events.push(Event::Automations);
                }
                let tune = egui::include_image!("../../../../assets/menu/tune.svg");
                if row(ui, tune, t("hub.customizations"), None, false).clicked() {
                    self.events.push(Event::Customize(Item::Agents));
                }
                ui.add_space(2.0);
                let open: Vec<String> = chat
                    .tabs()
                    .iter()
                    .filter_map(|t| t.conversation.session.clone())
                    .collect();
                let clearable = self.history.clearable(&open);
                self.sessions_header(ui, clearable, &open);
                if let Some(text) = &mut self.search {
                    ui.add(input::single(text, t("hub.searchChats")).desired_width(f32::INFINITY));
                }
                // Abajo quedan «Listo» (si hay algo) y Configuración: la lista ocupa lo que sobra.
                let finished = self.history.done_count(&open);
                let show_done = finished > 0 && !self.only_open;
                let mut below = ROW + 24.0;
                if show_done {
                    below += ROW + if self.done_open { ROW * 6.0 } else { 0.0 };
                }
                let height = (ui.available_height() - below).max(ROW * 3.0);
                let add = ScrollArea::vertical()
                    .id_salt("chat-sessions")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.chats(ui, chat, &mut events))
                    .inner;
                if add {
                    self.new_session(chat, chat.conversation.agent);
                }
                if show_done {
                    self.done_group(ui, finished);
                    if self.done_open {
                        let filter = self.search.clone().unwrap_or_default();
                        ScrollArea::vertical()
                            .id_salt("chat-done")
                            .max_height(ROW * 6.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                if let Ok((mut list, rest)) =
                                    self.history.saved(&open, &filter, true)
                                {
                                    list.extend(rest);
                                    self.history.rows(ui, &list, &mut events);
                                }
                            });
                    }
                }
                // Configuración queda abajo del todo.
                let rest = ui.available_height() - ROW;
                ui.add_space(rest.max(10.0));
                settings(ui);
            });
        self.history.dialogs(ui.ctx(), &mut events);
        self.events
            .extend(events.into_iter().map(|event| match event {
                usage::Event::Resume { session, title } => Event::Resume { session, title },
                usage::Event::Error(text) => Event::Error(text),
            }));
    }

    /// Los grupos «Fijados» y «Recientes». En cada uno, primero las abiertas y después las
    /// guardadas, con la misma fila. Devuelve si se pulsó el «+».
    fn chats(&mut self, ui: &mut Ui, chat: &mut Chat, events: &mut Vec<usage::Event>) -> bool {
        let filter = self.search.clone().unwrap_or_default();
        // Las que ya están abiertas no se repiten.
        let open: Vec<String> = chat
            .tabs()
            .iter()
            .filter_map(|t| t.conversation.session.clone())
            .collect();
        let (mut pinned_tabs, mut recent_tabs) = (Vec::new(), Vec::new());
        // Un chat nuevo no sale hasta que se le manda algo.
        for tab in chat.tabs().iter().filter(|t| !t.blank()) {
            let title = tab.title().unwrap_or_else(|| t("chat.newChat").to_owned());
            if !title.to_lowercase().contains(&filter.to_lowercase()) {
                continue;
            }
            let c = &tab.conversation;
            let pinned = c
                .session
                .as_ref()
                .map(|id| self.history.pinned(c.agent.command(), id));
            let row = (tab.id, title, c.agent, c.running, pinned);
            if pinned == Some(true) {
                pinned_tabs.push(row);
            } else {
                recent_tabs.push(row);
            }
        }
        let (pinned, mut recent, waiting) = if self.only_open {
            (Vec::new(), Vec::new(), None)
        } else {
            match self.history.saved(&open, &filter, false) {
                Ok((pinned, recent)) => (pinned, recent, None),
                Err(text) => (Vec::new(), Vec::new(), Some(text)),
            }
        };
        let mut picked = None;
        let front = chat.id;
        let mut open_rows = |ui: &mut Ui, rows: Vec<OpenTab>| {
            for (id, title, agent, running, pinned) in rows {
                let pick = ui
                    .push_id(("chat-tab", id), |ui| {
                        open_row(ui, agent, &title, id == front, running, pinned)
                    })
                    .inner;
                if let Some(pick) = pick {
                    picked = Some((id, pick));
                }
            }
        };

        if !pinned_tabs.is_empty() || !pinned.is_empty() {
            group_header(ui, t("hub.pinned"), &mut self.pinned_folded);
            if !self.pinned_folded {
                open_rows(ui, pinned_tabs);
                self.history.rows(ui, &pinned, events);
            }
        }
        let header = group_header(ui, t("hub.recent"), &mut self.recent_folded);
        let add = add_button(ui, header);
        if !self.recent_folded {
            // Las abiertas se ven siempre; las guardadas completan hasta el tope, salvo al buscar.
            let room = RECENT.saturating_sub(recent_tabs.len());
            let more = filter.is_empty() && recent.len() > room;
            if more && !self.show_all {
                recent.truncate(room);
            }
            open_rows(ui, recent_tabs);
            if let Some(text) = waiting {
                self.history.notice(ui, &text);
            }
            self.history.rows(ui, &recent, events);
            let label = if self.show_all {
                "hub.seeLess"
            } else {
                "hub.seeAll"
            };
            if more && more_row(ui, t(label)) {
                self.show_all = !self.show_all;
            }
        }

        if let Some((id, pick)) = picked {
            let session = chat.tabs().iter().find(|t| t.id == id).and_then(|t| {
                let c = &t.conversation;
                Some((c.agent.command(), c.session.clone()?))
            });
            match (pick, session) {
                (OpenPick::Switch, _) => {
                    chat.switch(id);
                    self.focus = true;
                }
                (OpenPick::Close, _) => chat.close(id),
                (OpenPick::Pin, Some((command, session))) => {
                    self.history.toggle_pin(command, &session);
                }
                (OpenPick::Finish, Some((command, session))) => {
                    self.history.finish(command, &session);
                    chat.close(id);
                }
                _ => {}
            }
        }
        add
    }
}
