//! La columna de chats: las conversaciones abiertas y el historial en una sola lista y, abajo,
//! «Personalización» y los ajustes.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, FontId, Frame, Id, ImageSource, Margin, Rect, ScrollArea, Sense, Ui, pos2, vec2,
};

use super::customize::{Item, PINNED};
use super::{ChatPanel, Event};
use crate::functions::chat::{Agent, Chat};
use crate::i18n::t;
use crate::ui::glyphs::{chevron, typing_dots};
use crate::ui::theme::{ACCENT, ACCENT_BG, MUTED, TEXT, overlay};
use crate::widgets::features::usage;

const ROW: f32 = 26.0;
/// Cada cuánto se vuelven a contar los apartados.
const RECOUNT: Duration = Duration::from_secs(5);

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

/// La cabecera de un apartado: el nombre, un número en una píldora y una línea fina hasta el borde.
fn heading(ui: &mut Ui, text: &str, count: Option<usize>) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let y = rect.center().y;
    let title = ui.painter().text(
        pos2(rect.left() + 8.0, y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(11.5),
        TEXT.get().gamma_multiply(0.75),
    );
    let mut left = title.right() + 8.0;
    if let Some(count) = count.filter(|&n| n > 0) {
        let number = ui.painter().layout_no_wrap(
            count.to_string(),
            FontId::proportional(10.0),
            ACCENT.get(),
        );
        let pill = Rect::from_min_size(
            pos2(left, y - 8.0),
            vec2(number.size().x.max(6.0) + 10.0, 16.0),
        );
        ui.painter().rect_filled(pill, 8.0, ACCENT_BG.get());
        ui.painter().galley(
            pos2(
                pill.center().x - number.size().x / 2.0,
                y - number.size().y / 2.0,
            ),
            number,
            ACCENT.get(),
        );
        left = pill.right() + 8.0;
    }
    let right = rect.right() - 8.0;
    if right > left {
        ui.painter().hline(left..=right, y, (1.0, overlay(14)));
    }
}

/// «Nueva sesión»: un botón ancho, redondeado y con borde de acento, partido en dos como el de
/// commit. Devuelve (la parte principal, la flecha que despliega los agentes).
fn new_session_button(ui: &mut Ui, label: &str) -> (egui::Response, egui::Response) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let (main, more) = rect.split_left_right_at_x(rect.right() - 30.0);
    let main_response = ui.interact(main, Id::unique("chat-new-main"), Sense::click());
    let more_response = ui.interact(more, Id::unique("chat-new-more"), Sense::click());
    let hot = main_response.hovered() || more_response.hovered();
    let painter = ui.painter();
    painter.rect_filled(rect, 15.0, overlay(6));
    // Cada mitad se resalta por su cuenta; por donde se tocan, el resalte va recto.
    let left = egui::CornerRadius {
        nw: 15,
        sw: 15,
        ne: 0,
        se: 0,
    };
    let right = egui::CornerRadius {
        nw: 0,
        sw: 0,
        ne: 15,
        se: 15,
    };
    if main_response.hovered() {
        painter.rect_filled(main, left, ACCENT_BG.get());
    }
    if more_response.hovered() {
        painter.rect_filled(more, right, ACCENT_BG.get());
    }
    let edge = ACCENT.get().gamma_multiply(if hot { 0.9 } else { 0.5 });
    painter.rect_stroke(
        rect,
        15.0,
        egui::Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    painter.vline(
        more.left(),
        more.y_range().shrink(6.0),
        egui::Stroke::new(1.0, edge),
    );
    let color = if main_response.hovered() {
        ACCENT.get()
    } else {
        TEXT.get()
    };
    let plus = pos2(main.left() + 18.0, main.center().y);
    let stroke = egui::Stroke::new(1.4, color);
    painter.line_segment([plus + vec2(-4.5, 0.0), plus + vec2(4.5, 0.0)], stroke);
    painter.line_segment([plus + vec2(0.0, -4.5), plus + vec2(0.0, 4.5)], stroke);
    painter.text(
        pos2(main.left() + 32.0, main.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        color,
    );
    let arrow = if more_response.hovered() {
        ACCENT.get()
    } else {
        MUTED.get()
    };
    chevron(painter, more.center() - vec2(2.0, 0.0), true, arrow);
    (main_response, more_response)
}

/// Una conversación abierta. Devuelve (traerla delante, cerrarla).
fn open_row(ui: &mut Ui, agent: Agent, title: &str, active: bool, busy: bool) -> (bool, bool) {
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
        let icon = match agent {
            Agent::Claude => egui::include_image!("../../../../assets/menu/chat.svg"),
            Agent::Codex => egui::include_image!("../../../../assets/menu/code.svg"),
            Agent::Copilot => egui::include_image!("../../../../assets/menu/smart_toy.svg"),
            Agent::OpenCode => egui::include_image!("../../../../assets/menu/terminal.svg"),
        };
        let tint = if active { ACCENT.get() } else { MUTED.get() };
        egui::Image::new(icon).tint(tint).paint_at(ui, at);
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
    (response.on_hover_text(title).clicked() && !closed, closed)
}

impl ChatPanel {
    /// La columna de chats. `settings` dibuja la fila de Configuración.
    pub fn sessions(
        &mut self,
        ui: &mut Ui,
        chat: &mut Chat,
        project: &Path,
        settings: impl FnOnce(&mut Ui),
    ) {
        self.history.refresh(ui.ctx(), Some(project));
        if self
            .counted
            .as_ref()
            .is_none_or(|(p, at, _)| p != project || at.elapsed() > RECOUNT)
        {
            let counts = Item::counts(project);
            self.counted = Some((project.to_path_buf(), Instant::now(), counts));
        }
        let mut events = Vec::new();
        Frame::NONE
            .inner_margin(Margin::symmetric(6, 8))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing.y = 1.0;
                let (new, more) = new_session_button(ui, t("hub.newSession"));
                // El botón empieza con el agente actual; con la flecha se elige otro.
                let mut picked = new.clicked().then_some(chat.conversation.agent);
                egui::Popup::menu(&more.on_hover_text(t("chat.chooseAgent")))
                    .align(egui::RectAlign::BOTTOM_END)
                    .gap(4.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                    .info(egui::UiStackInfo::new(egui::UiKind::Menu))
                    .show(|ui| picked = super::agent_list(ui, chat.conversation.agent));
                if let Some(agent) = picked {
                    self.new_session(chat, agent);
                }
                ui.add_space(2.0);
                let open: Vec<String> = chat
                    .tabs()
                    .iter()
                    .filter_map(|t| t.conversation.session.clone())
                    .collect();
                let clearable = self.history.clearable(&open);
                let chats = Some(chat.tabs().len());
                heading(ui, t("hub.chats"), chats);
                // Abajo quedan los apartados: la lista ocupa lo que sobra.
                let button = if clearable { 32.0 } else { 0.0 };
                let below = (PINNED.len() as f32 + 2.0) * (ROW + 1.0) + 52.0 + button;
                let height = (ui.available_height() - below).max(ROW * 3.0);
                ScrollArea::vertical()
                    .id_salt("chat-sessions")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.chats(ui, chat, &mut events));
                self.history.clear_row(ui, &open);
                heading(ui, t("hub.customize"), None);
                for item in PINNED {
                    let count = self.counted.as_ref().and_then(|(_, _, c)| c.get(&item));
                    if row(ui, item.icon(), item.label(), count.copied(), false).clicked() {
                        self.events.push(Event::Customize(item));
                    }
                }
                let more = egui::include_image!("../../../../assets/menu/more_horiz.svg");
                let rest = Item::ALL.len() - PINNED.len();
                if row(ui, more, t("hub.seeMore"), Some(rest), false).clicked() {
                    self.events.push(Event::Customize(Item::AgentsMd));
                }
                // Configuración queda abajo del todo, aparte de los apartados.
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

    /// Primero las abiertas y después las guardadas, con la misma fila.
    fn chats(&mut self, ui: &mut Ui, chat: &mut Chat, events: &mut Vec<usage::Event>) {
        let front = chat.id;
        let (mut switch, mut close) = (None, None);
        for tab in chat.tabs() {
            let title = tab.title().unwrap_or_else(|| t("chat.newChat").to_owned());
            let (picked, closed) = ui
                .push_id(("chat-tab", tab.id), |ui| {
                    let c = &tab.conversation;
                    open_row(ui, c.agent, &title, tab.id == front, c.running)
                })
                .inner;
            switch = switch.or(picked.then_some(tab.id));
            close = close.or(closed.then_some(tab.id));
        }
        // Las que ya están abiertas no se repiten.
        let open: Vec<String> = chat
            .tabs()
            .iter()
            .filter_map(|t| t.conversation.session.clone())
            .collect();
        if let Some(id) = close {
            chat.close(id);
        } else if let Some(id) = switch {
            chat.switch(id);
            self.focus = true;
        }
        self.history.rows(ui, &open, events);
    }
}
