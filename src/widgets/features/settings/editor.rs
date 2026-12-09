//! Ajustes del editor, a la manera de la pantalla de configuración de un IDE: buscador,
//! apartados a la izquierda y la lista a la derecha. Como en la app anterior, no todo se aplica:
//! lo que es solo vista sale apagado.

use eframe::egui::{
    self, Align2, FontId, Margin, RichText, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};

use crate::functions::{system::prefs, system::storage};
use crate::i18n::t;
use crate::ui::theme::{self, ACCENT, LINE, MUTED, TEXT, overlay};
use crate::ui::{dialog, input};
use crate::widgets::layout::menu::{self, SelectStyle};

#[derive(Clone, Copy, PartialEq)]
enum Id {
    FontSize,
    FontFamily,
    Ligatures,
    MdPreview,
    WordWrap,
    LineNumbers,
    FormatOnSave,
    ChatSuggestions,
    SteeringMax,
    AgentNotes,
    AutoSave,
}

enum Control {
    /// Un valor que se enseña pero no se puede cambiar.
    Fixed(&'static str),
    Check(bool),
    /// Lista de opciones; la primera es la de partida.
    Select(&'static [&'static str]),
    Text,
}

struct Setting {
    id: Id,
    group: usize,
    title: &'static str,
    help: &'static str,
    control: Control,
}

const GROUPS: [&str; 5] = [
    "ed.g.all",
    "ed.g.font",
    "ed.g.text",
    "ed.g.files",
    "ed.g.agents",
];

const SETTINGS: [Setting; 11] = [
    Setting {
        id: Id::FontSize,
        group: 1,
        title: "ed.fontSize.t",
        help: "ed.fontSize.h",
        control: Control::Fixed("14"),
    },
    Setting {
        id: Id::FontFamily,
        group: 1,
        title: "ed.fontFamily.t",
        help: "ed.fontFamily.h",
        control: Control::Text,
    },
    Setting {
        id: Id::Ligatures,
        group: 1,
        title: "ed.ligatures.t",
        help: "ed.ligatures.h",
        control: Control::Check(true),
    },
    Setting {
        id: Id::MdPreview,
        group: 2,
        title: "ed.mdPreview.t",
        help: "ed.mdPreview.h",
        control: Control::Check(true),
    },
    Setting {
        id: Id::WordWrap,
        group: 2,
        title: "ed.wordWrap.t",
        help: "ed.wordWrap.h",
        control: Control::Select(&["off", "on"]),
    },
    Setting {
        id: Id::LineNumbers,
        group: 2,
        title: "ed.lineNumbers.t",
        help: "ed.lineNumbers.h",
        control: Control::Check(true),
    },
    Setting {
        id: Id::FormatOnSave,
        group: 3,
        title: "ed.formatOnSave.t",
        help: "ed.formatOnSave.h",
        control: Control::Check(false),
    },
    Setting {
        id: Id::ChatSuggestions,
        group: 4,
        title: "ed.chatSuggestions.t",
        help: "ed.chatSuggestions.h",
        control: Control::Check(true),
    },
    Setting {
        id: Id::SteeringMax,
        group: 4,
        title: "ed.steeringMax.t",
        help: "ed.steeringMax.h",
        control: Control::Text,
    },
    Setting {
        id: Id::AgentNotes,
        group: 4,
        title: "ed.agentNotes.t",
        help: "ed.agentNotes.h",
        control: Control::Check(false),
    },
    Setting {
        id: Id::AutoSave,
        group: 3,
        title: "ed.autoSave.t",
        help: "ed.autoSave.h",
        control: Control::Select(&["off", "afterDelay", "onFocusChange"]),
    },
];

pub struct Editor {
    query: String,
    /// 0 = todos.
    group: usize,
    font: String,
    steering: String,
    md_preview: bool,
    chat_suggestions: bool,
}

impl Editor {
    pub fn new() -> Self {
        let steering = storage::setting("steering_max_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(3000);
        Self {
            query: String::new(),
            group: 0,
            font: prefs::editor_font().unwrap_or_else(|| prefs::DEFAULT_EDITOR_FONT.into()),
            steering: steering.to_string(),
            md_preview: prefs::md_preview(),
            chat_suggestions: prefs::chat_suggestions(),
        }
    }

    /// Devuelve si hay que cerrarlo.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let screen = ctx.content_rect();
        let width = 820.0_f32.min(screen.width() - 40.0);
        let height = (screen.height() * 0.56).max(200.0);
        dialog::show(
            ctx,
            "editor-settings",
            width,
            Some(t("editor.title")),
            |ui| {
                ui.add(input::single(&mut self.query, t("editor.search")));
                let (area, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                let (nav, list) = area.split_left_right_at_x(area.left() + 144.0);
                ui.painter().vline(
                    nav.right() - 6.0,
                    nav.y_range(),
                    Stroke::new(1.0, LINE.get()),
                );
                let mut nav_ui = ui.new_child(UiBuilder::new().max_rect(nav));
                self.nav(&mut nav_ui, nav.width() - 12.0);
                let mut list_ui = ui.new_child(UiBuilder::new().max_rect(list));
                ScrollArea::vertical()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, false])
                    .max_height(height)
                    .min_scrolled_height(height)
                    .show(&mut list_ui, |ui| self.list(ui));
            },
        )
    }

    fn nav(&mut self, ui: &mut Ui, width: f32) {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, name) in GROUPS.iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click());
            let active = self.group == i;
            if active {
                ui.painter()
                    .rect_filled(rect, 3.0, ACCENT.get().gamma_multiply(0.3));
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 3.0, overlay(15));
            }
            ui.painter().text(
                pos2(rect.left() + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                t(name),
                FontId::proportional(12.0),
                if active { TEXT.get() } else { MUTED.get() },
            );
            if response.clicked() {
                self.group = i;
            }
        }
    }

    fn list(&mut self, ui: &mut Ui) {
        let query = self.query.trim().to_lowercase();
        let mut any = false;
        for setting in &SETTINGS {
            let in_group = self.group == 0 || setting.group == self.group;
            let text = format!("{} {}", t(setting.title), t(setting.help)).to_lowercase();
            if in_group && text.contains(&query) {
                any = true;
                self.setting(ui, setting);
            }
        }
        if !any {
            dialog::text(ui, t("editor.none"));
        }
    }

    fn setting(&mut self, ui: &mut Ui, setting: &Setting) {
        let applies = matches!(
            setting.id,
            Id::FontFamily | Id::MdPreview | Id::ChatSuggestions | Id::SteeringMax
        );
        let shown = egui::Frame::NONE
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("ed.prefix")).size(13.0).color(MUTED.get()));
                    ui.label(RichText::new(t(setting.title)).size(13.0).color(TEXT.get()));
                });
                let help = RichText::new(t(setting.help)).size(12.0).color(MUTED.get());
                // El tema deja los controles sin fondo: las casillas necesitan que se les vea.
                let widgets = &mut ui.visuals_mut().widgets;
                for state in [
                    &mut widgets.noninteractive,
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                ] {
                    state.bg_fill = overlay(20);
                    state.bg_stroke = Stroke::new(1.0, LINE.get());
                }
                ui.add_enabled_ui(applies, |ui| match setting.control {
                    Control::Check(preset) => {
                        // Los que se guardan, con su clave; el resto solo se muestra.
                        let saved = match setting.id {
                            Id::MdPreview => Some((&mut self.md_preview, "editor_md_preview")),
                            Id::ChatSuggestions => {
                                Some((&mut self.chat_suggestions, "chat_suggestions"))
                            }
                            _ => None,
                        };
                        let mut value = saved.as_ref().map_or(preset, |(v, _)| **v);
                        ui.horizontal_top(|ui| {
                            if ui.add(egui::Checkbox::without_text(&mut value)).changed()
                                && let Some((field, key)) = saved
                            {
                                *field = value;
                                prefs::set(key, value);
                            }
                            ui.add(egui::Label::new(help).wrap());
                        });
                    }
                    Control::Fixed(value) => {
                        ui.add(egui::Label::new(help).wrap());
                        let mut value = value.to_owned();
                        ui.add(input::single(&mut value, "").desired_width(360.0));
                    }
                    Control::Select(values) => {
                        ui.add(egui::Label::new(help).wrap());
                        let options: Vec<_> = values.iter().map(|v| (*v, *v, "")).collect();
                        // Aún no se puede cambiar: ninguno de estos ajustes se aplica aquí.
                        menu::select(ui, &options, values[0], 360.0, SelectStyle::Compact);
                    }
                    Control::Text => {
                        ui.add(egui::Label::new(help).wrap());
                        self.text(ui, setting.id);
                    }
                })
                .response
            });
        if !applies {
            shown.inner.on_disabled_hover_text(t("ed.viewOnly"));
        }
        // La barra de acento al pasar el ratón.
        let rect = shown.response.rect;
        if ui.rect_contains_pointer(rect) {
            ui.painter().vline(
                rect.left() + 1.0,
                rect.y_range(),
                Stroke::new(2.0, ACCENT.get()),
            );
        }
    }

    fn text(&mut self, ui: &mut Ui, id: Id) {
        if id == Id::FontFamily {
            let field = ui.add(input::single(&mut self.font, "").desired_width(360.0));
            // La fuente se busca al terminar de escribir, no en cada letra.
            if field.lost_focus() {
                prefs::set("editor_font", self.font.trim());
                theme::set_editor_font(ui.ctx(), Some(&self.font));
            }
        } else {
            let field = ui.add(input::single(&mut self.steering, "").desired_width(360.0));
            if field.changed()
                && let Ok(tokens) = self.steering.trim().parse::<u64>()
                && tokens >= 500
            {
                prefs::set("steering_max_tokens", tokens);
            }
        }
    }
}
