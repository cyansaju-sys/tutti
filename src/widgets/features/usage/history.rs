//! La sección «Historial» del consumo: las sesiones del proyecto, con retomar, fijar, renombrar,
//! borrar y vaciar (las fijadas no se borran). Borrar manda a la papelera.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Context, FontId, Key, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

use super::Event;
use crate::functions::ai::history::{self, Marks, Session};
use crate::functions::ai::usage;
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Answer, Confirm, Kind};
use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, LINE, MUTED, TEXT};
use crate::widgets::features::agents::icon;
use crate::widgets::layout::menu;

const REFRESH: Duration = Duration::from_secs(30);
const ROW: f32 = 26.0;
const FOOTER: f32 = 36.0;

type Loaded = (PathBuf, Result<Vec<Session>, String>);

#[derive(Default)]
pub struct History {
    project: Option<PathBuf>,
    /// `None` mientras se lee por primera vez.
    sessions: Option<Result<Vec<Session>, String>>,
    asking: Option<Receiver<Loaded>>,
    asked: Option<Instant>,
    marks: Option<Marks>,
    renaming: Option<(Session, String, bool)>,
    /// Lo que se va a borrar y la pregunta.
    deleting: Option<(Vec<Session>, Confirm)>,
}

enum Pick {
    Resume,
    Pin,
    Done,
    Rename,
    Delete,
}

/// Las opciones de una sesión (el menú «⋯» y el del botón derecho).
fn options(ui: &mut Ui, pinned: bool, done: bool, deletable: bool, pick: &mut Option<Pick>) {
    ui.set_width(170.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut row = |ui: &mut Ui, label: &str, chosen: Pick| {
        if menu::item(ui, label, None, true).clicked() {
            *pick = Some(chosen);
            ui.close();
        }
    };
    row(ui, t("us.resume"), Pick::Resume);
    let pin = if pinned { "us.unpin" } else { "us.pin" };
    row(ui, t(pin), Pick::Pin);
    row(
        ui,
        t(if done { "us.reopen" } else { "us.markDone" }),
        Pick::Done,
    );
    row(ui, t("us.renameItem"), Pick::Rename);
    if !pinned && deletable {
        menu::separator(ui);
        row(ui, t("us.deleteItem"), Pick::Delete);
    }
}

fn note(ui: &mut Ui, text: &str) {
    let text = egui::RichText::new(text).size(11.0).color(MUTED.get());
    ui.add(egui::Label::new(text).wrap());
}

impl History {
    /// Cuántas hay, para la cabecera.
    pub fn count(&self) -> usize {
        match &self.sessions {
            Some(Ok(list)) => list.len(),
            _ => 0,
        }
    }

    /// Lee en otro hilo al cambiar de proyecto y cada tanto.
    pub fn refresh(&mut self, ctx: &Context, project: Option<&Path>) {
        if self.project.as_deref() != project {
            self.project = project.map(Path::to_path_buf);
            self.sessions = None;
            self.asking = None;
            self.asked = None;
        }
        if let Some(result) = &self.asking
            && let Ok((from, sessions)) = result.try_recv()
        {
            self.asking = None;
            if self.project.as_ref() == Some(&from) {
                self.sessions = Some(sessions);
            }
        }
        let due = self.asked.is_none_or(|at| at.elapsed() >= REFRESH);
        if let Some(project) = self.project.clone()
            && due
            && self.asking.is_none()
        {
            let (send, receive) = channel();
            let wake = ctx.clone();
            std::thread::spawn(move || {
                let sessions = history::load(&project);
                let _ = send.send((project, sessions));
                wake.request_repaint();
            });
            self.asking = Some(receive);
            self.asked = Some(Instant::now());
        }
    }

    /// Las guardadas del proyecto sin las de `open`, repartidas en fijadas y las demás. Si aún se
    /// están leyendo, o no se pudo, devuelve el aviso.
    pub fn saved(
        &mut self,
        open: &[String],
        filter: &str,
        done: bool,
    ) -> Result<(Vec<Session>, Vec<Session>), String> {
        let list = match &self.sessions {
            None => return Err(t("us.reading").to_owned()),
            Some(Err(error)) => return Err(error.clone()),
            Some(Ok(list)) => list,
        };
        let marks = self.marks.get_or_insert_with(Marks::load);
        Ok(marks
            .select(list, open, filter, done)
            .into_iter()
            .cloned()
            .partition(|s| marks.pinned(s)))
    }

    /// Esas sesiones en filas seguidas y sin desplazamiento propio: para la columna de chats.
    pub fn rows(&mut self, ui: &mut Ui, list: &[Session], events: &mut Vec<Event>) {
        let marks = self.marks.get_or_insert_with(Marks::load);
        let mut chosen = None;
        let now = usage::now_ms();
        for session in list {
            if let Some(pick) = row(ui, session, marks, now, false) {
                chosen = Some((pick, session.clone()));
            }
        }
        if let Some((pick, session)) = chosen {
            self.act(pick, session, events);
        }
    }

    pub fn notice(&self, ui: &mut Ui, text: &str) {
        note(ui, text);
    }

    /// Si la conversación abierta de ese agente y esa sesión está fijada.
    pub fn pinned(&mut self, command: &str, id: &str) -> bool {
        self.marks
            .get_or_insert_with(Marks::load)
            .pinned_key(&format!("{command}:{id}"))
    }

    /// La fija o la desfija.
    pub fn toggle_pin(&mut self, command: &str, id: &str) {
        self.marks
            .get_or_insert_with(Marks::load)
            .toggle_pin(format!("{command}:{id}"));
    }

    /// Da por terminada una conversación abierta (la de ese agente y esa sesión).
    pub fn finish(&mut self, command: &str, id: &str) {
        self.marks
            .get_or_insert_with(Marks::load)
            .mark_done(format!("{command}:{id}"));
    }

    /// Cuántas guardadas se dieron por terminadas (sin las abiertas).
    pub fn done_count(&mut self, open: &[String]) -> usize {
        let Some(Ok(list)) = &self.sessions else {
            return 0;
        };
        let marks = self.marks.get_or_insert_with(Marks::load);
        list.iter()
            .filter(|s| marks.done(s) && !open.contains(&s.id))
            .count()
    }

    /// Las guardadas que se pueden borrar: sin las fijadas ni las abiertas.
    fn removable(&mut self, open: &[String]) -> Vec<Session> {
        let Some(Ok(list)) = &self.sessions else {
            return Vec::new();
        };
        let marks = self.marks.get_or_insert_with(Marks::load);
        list.iter()
            .filter(|s| s.deletable() && !marks.pinned(s) && !open.contains(&s.id))
            .cloned()
            .collect()
    }

    /// ¿Hay algo que limpiar? (para dejar sitio al botón de la columna de chats).
    pub fn clearable(&mut self, open: &[String]) -> bool {
        !self.removable(open).is_empty()
    }

    /// «Borrar historial» de la columna de chats: pregunta si se borra lo guardado (menos lo fijado y
    /// lo abierto).
    pub fn clear(&mut self, open: &[String]) {
        let removable = self.removable(open);
        if !removable.is_empty() {
            self.ask(removable);
        }
    }

    fn ask(&mut self, removable: Vec<Session>) {
        let n = removable.len().to_string();
        let question = Confirm::new(tv("us.clearBody", &[("n", &n)]), t("us.deleteAll"))
            .title(t("us.clearTitle"))
            .danger();
        self.deleting = Some((removable, question));
    }

    pub fn show(&mut self, ui: &mut Ui, events: &mut Vec<Event>) {
        if self.project.is_none() {
            return note(ui, t("us.openProject"));
        }
        let list = match &self.sessions {
            None => return note(ui, t("us.reading")),
            Some(Err(error)) => return note(ui, error),
            Some(Ok(list)) if list.is_empty() => return note(ui, t("us.noSessions")),
            Some(Ok(list)) => list.clone(),
        };
        let marks = self.marks.get_or_insert_with(Marks::load);
        let mut ordered: Vec<&Session> = list.iter().collect();
        // Las fijadas primero; el resto conserva su orden.
        ordered.sort_by_key(|s| !marks.pinned(s));
        let removable: Vec<Session> = list
            .iter()
            .filter(|s| s.deletable() && !marks.pinned(s))
            .cloned()
            .collect();

        let height = (ui.available_height() - FOOTER).max(ROW);
        let mut chosen = None;
        let now = usage::now_ms();
        ScrollArea::vertical()
            .id_salt("history")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for session in ordered {
                    if let Some(pick) = row(ui, session, marks, now, true) {
                        chosen = Some((pick, session.clone()));
                    }
                }
            });
        if let Some((pick, session)) = chosen {
            self.act(pick, session, events);
        }
        if !removable.is_empty() {
            ui.add_space(6.0);
            if clear_button(ui) {
                self.ask(removable);
            }
        }
    }

    fn act(&mut self, pick: Pick, session: Session, events: &mut Vec<Event>) {
        let marks = self.marks.get_or_insert_with(Marks::load);
        let title = marks.title(&session).to_owned();
        match pick {
            Pick::Resume => events.push(Event::Resume { session, title }),
            Pick::Pin => marks.toggle_pin(session.key()),
            Pick::Done => marks.toggle_done(&session),
            Pick::Rename => self.renaming = Some((session, title, true)),
            Pick::Delete => {
                let message = tv(
                    "us.deleteBody",
                    &[("title", &title), ("agent", session.agent())],
                );
                let question = Confirm::new(message, t("us.delete"))
                    .title(t("us.deleteTitle"))
                    .danger();
                self.deleting = Some((vec![session], question));
            }
        }
    }

    pub fn dialogs(&mut self, ctx: &Context, events: &mut Vec<Event>) {
        self.rename_dialog(ctx);
        let Some((sessions, question)) = &mut self.deleting else {
            return;
        };
        let Some(answer) = question.show(ctx) else {
            return;
        };
        if answer == Answer::Accept {
            let mut deleted = Vec::new();
            for session in sessions.iter() {
                match history::delete(session) {
                    Ok(()) => deleted.push(session.key()),
                    Err(e) => events.push(Event::Error(tv("us.deleteFailed", &[("message", &e)]))),
                }
            }
            // Fuera ya de la lista, y se vuelve a leer.
            if let Some(Ok(list)) = &mut self.sessions {
                list.retain(|s| !deleted.contains(&s.key()));
            }
            self.asked = None;
        }
        self.deleting = None;
    }

    fn rename_dialog(&mut self, ctx: &Context) {
        let Some((session, name, fresh)) = &mut self.renaming else {
            return;
        };
        let first = std::mem::take(fresh);
        let (mut save, mut cancel) = (false, false);
        let closed = dialog::show(
            ctx,
            "session-rename",
            420.0,
            Some(t("us.renameTitle")),
            |ui| {
                let field = dialog::field(ui, name, "");
                if first {
                    field.request_focus();
                }
                save = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                dialog::text(ui, t("us.renameNote"));
                dialog::actions(ui, |ui| {
                    save |= dialog::button(ui, t("us.save"), Kind::Primary, true).clicked();
                    cancel = dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked();
                });
            },
        );
        if first {
            ctx.request_repaint();
        }
        if save {
            self.marks
                .get_or_insert_with(Marks::load)
                .rename(session, name);
        }
        if save || cancel || closed {
            self.renaming = None;
        }
    }
}

/// Con el logo del agente delante. Con `dot`, las fijadas llevan además un punto: en la columna de
/// chats no hace falta porque van en su propio grupo.
fn row(ui: &mut Ui, session: &Session, marks: &Marks, now: u64, dot: bool) -> Option<Pick> {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let pinned = marks.pinned(session);
    let more = Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(20.0, 20.0));
    // Propio de cada lista: la misma sesión puede estar a la vez en la columna de chats y en «Consumo».
    let id = ui.scope_id().with(("session-more", session.key()));
    let button = ui.interact(more, id, Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&button));
    let hot = ui.rect_contains_pointer(rect) || open;
    if hot {
        ui.painter().rect_filled(rect, 4.0, ACCENT_BG.get());
    }
    let y = rect.center().y;
    let mut x = rect.left() + 8.0;
    if dot && pinned {
        ui.painter()
            .circle_filled(pos2(x + 2.0, y), 3.0, ACCENT.get());
        x += 12.0;
    }
    let logo = Rect::from_center_size(pos2(x + 7.0, y), vec2(13.0, 13.0));
    icon::paint(ui, logo, session.agent(), &session.command);
    x += 21.0;
    let right = if hot {
        ui.painter().text(
            more.center(),
            Align2::CENTER_CENTER,
            "⋯",
            FontId::proportional(14.0),
            if button.hovered() {
                TEXT.get()
            } else {
                MUTED.get()
            },
        );
        more.left()
    } else {
        let age = ui.painter().text(
            pos2(rect.right() - 6.0, y),
            Align2::RIGHT_CENTER,
            history::ago(session.end, now),
            FontId::proportional(11.0),
            MUTED.get(),
        );
        age.left()
    };
    let clip = Rect::from_min_max(rect.min, pos2(right - 6.0, rect.bottom()));
    ui.painter_at(clip).text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        marks.title(session),
        FontId::proportional(12.0),
        TEXT.get(),
    );
    let mut pick = None;
    let done = marks.done(session);
    egui::Popup::menu(&button).show(|ui| options(ui, pinned, done, session.deletable(), &mut pick));
    response.context_menu(|ui| options(ui, pinned, done, session.deletable(), &mut pick));
    let tip = format!(
        "{} · {} — {}",
        session.agent(),
        tv("us.tokens", &[("n", &usage::tokens(session.tokens))]),
        t("us.resumeTip")
    );
    if response.on_hover_text(tip).clicked() && !button.hovered() {
        pick = Some(Pick::Resume);
    }
    pick
}

fn clear_button(ui: &mut Ui) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let (line, color) = if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 8.0, DANGER.get().gamma_multiply(0.1));
        (DANGER.get().gamma_multiply(0.5), DANGER.get())
    } else {
        (LINE.get(), MUTED.get())
    };
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        t("us.clear"),
        FontId::proportional(12.0),
        color,
    );
    response.on_hover_text(t("us.clearTip")).clicked()
}
