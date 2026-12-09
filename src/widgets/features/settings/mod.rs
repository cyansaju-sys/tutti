//! El engranaje de la barra lateral: su menú (el `settingsMenuItems` de la app anterior) y los
//! diálogos que abre.

mod editor;
mod shortcuts;
mod theme_picker;

use eframe::egui::{self, Align2, FontId, Image, Rect, RectAlign, Sense, Ui, pos2, vec2};

use crate::functions::{system::appearance, system::prefs};
use crate::i18n::{self, Pref, t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::theme::{self, ACCENT, ACCENT_BG, DANGER, MUTED, TEXT};
use crate::ui::{icons, input};
use crate::widgets::layout::menu;

const BUTTON: f32 = 32.0;
const ICON: f32 = 20.0;

/// El diálogo abierto.
enum Dialog {
    Picker(theme_picker::Picker),
    Editor(editor::Editor),
    Shell {
        path: String,
        error: Option<String>,
        fresh: bool,
    },
    Shortcuts,
}

pub struct Settings {
    /// La barra lateral va a la derecha.
    pub right: bool,
    dialog: Option<Dialog>,
    /// Si el color de acento sigue al del sistema, y el último que se le conoció.
    accent: bool,
    color: Option<[u8; 3]>,
    /// La ventana tenía el foco en el fotograma anterior; `None` antes del primero.
    focused: Option<bool>,
    /// Un aviso para el pie.
    notice: Option<&'static str>,
    /// Se pidió el diálogo de Copilot.
    copilot: bool,
    /// Se pidió buscar una versión nueva.
    check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        icons::set_flavor(prefs::icon_flavor().map_or(0, |id| icons::flavor_index(&id)));
        Self {
            right: prefs::sidebar_right(),
            dialog: None,
            accent: prefs::system_accent(),
            color: None,
            focused: None,
            notice: None,
            copilot: false,
            check_updates: false,
        }
    }
}

impl Settings {
    /// Al empezar y al volver a la ventana: el sistema puede haber cambiado de tema o de color.
    pub fn sync(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let before = self.focused.replace(focused);
        let follows = self.accent || theme::saved() == theme::Pref::System;
        if before.is_none() || (follows && focused && before == Some(false)) {
            self.repaint(ctx);
        }
    }

    fn repaint(&mut self, ctx: &egui::Context) {
        self.color = self.accent.then(appearance::system_accent).flatten();
        theme::set(ctx, theme::saved(), self.color);
    }

    pub fn take_notice(&mut self) -> Option<&'static str> {
        self.notice.take()
    }

    pub fn take_copilot(&mut self) -> bool {
        std::mem::take(&mut self.copilot)
    }

    pub fn take_check_updates(&mut self) -> bool {
        std::mem::take(&mut self.check_updates)
    }

    /// El botón del engranaje y su menú, que se abre al lado de la barra.
    pub fn gear(&mut self, ui: &mut Ui) {
        let (slot, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), BUTTON), Sense::click());
        let button = Rect::from_center_size(slot.center(), vec2(BUTTON, BUTTON));
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let hot = open || response.hovered();
        if hot {
            ui.painter().rect_filled(button, 6.0, ACCENT_BG.get());
        }
        Image::new(egui::include_image!("../../../../assets/menu/settings.svg"))
            .tint(if hot { ACCENT.get() } else { MUTED.get() })
            .paint_at(
                ui,
                Rect::from_center_size(button.center(), vec2(ICON, ICON)),
            );
        let response = response.on_hover_text(t("settings.title"));
        let align = if self.right {
            RectAlign::LEFT_END
        } else {
            RectAlign::RIGHT_END
        };
        egui::Popup::menu(&response)
            .align(align)
            .gap(8.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .info(egui::UiStackInfo::new(egui::UiKind::Menu))
            .show(|ui| {
                ui.set_width(230.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                self.items(ui);
            });
    }

    /// La fila «Configuración» de la columna de chats, con el mismo menú que el engranaje.
    pub fn row(&mut self, ui: &mut Ui) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let hot = open || response.hovered();
        if hot {
            ui.painter().rect_filled(rect, 6.0, ACCENT_BG.get());
        }
        let color = if hot { TEXT.get() } else { MUTED.get() };
        let at = pos2(rect.left() + 15.0, rect.center().y);
        Image::new(egui::include_image!("../../../../assets/menu/settings.svg"))
            .tint(color)
            .paint_at(ui, Rect::from_center_size(at, vec2(14.0, 14.0)));
        ui.painter().text(
            pos2(rect.left() + 29.0, rect.center().y),
            Align2::LEFT_CENTER,
            t("settings.title"),
            FontId::proportional(12.0),
            color,
        );
        egui::Popup::menu(&response)
            .align(RectAlign::RIGHT_END)
            .gap(8.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .info(egui::UiStackInfo::new(egui::UiKind::Menu))
            .show(|ui| {
                ui.set_width(230.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                self.items(ui);
            });
    }

    fn items(&mut self, ui: &mut Ui) {
        menu::submenu(ui, t("theme.group"), 230.0, |ui| {
            if menu::item(ui, t("theme.color"), None, true).clicked() {
                let kind = theme_picker::Kind::Colors(self.color);
                self.dialog = Some(Dialog::Picker(theme_picker::Picker::new(kind)));
            }
            if menu::item(ui, t("icons.title"), None, true).clicked() {
                let kind = theme_picker::Kind::Icons;
                self.dialog = Some(Dialog::Picker(theme_picker::Picker::new(kind)));
            }
            let mark = self.accent.then_some("✓");
            if menu::item(ui, t("theme.accent"), mark, true).clicked() {
                self.accent = !self.accent;
                prefs::set("system_accent", self.accent);
                self.repaint(ui.ctx());
                if self.accent && self.color.is_none() {
                    self.notice = Some(t("theme.accentNone"));
                }
            }
        });
        menu::submenu(ui, t("lang.title"), 200.0, |ui| {
            let current = i18n::pref();
            for (pref, key) in [
                (Pref::Auto, "lang.auto"),
                (Pref::Es, "lang.es"),
                (Pref::En, "lang.en"),
            ] {
                let mark = (pref == current).then_some("✓");
                if menu::item(ui, i18n::t(key), mark, true).clicked() {
                    i18n::set_pref(pref);
                    ui.ctx().request_repaint();
                }
            }
        });
        if menu::item(ui, t("editor.title"), None, true).clicked() {
            self.dialog = Some(Dialog::Editor(editor::Editor::new()));
        }
        if menu::item(ui, t("cp.menu"), None, true).clicked() {
            self.copilot = true;
        }
        if menu::item(ui, t("shell.title"), None, true).clicked() {
            self.dialog = Some(Dialog::Shell {
                path: prefs::custom_shell(),
                error: None,
                fresh: true,
            });
        }
        if menu::item(ui, t("dlg.shortcuts"), None, true).clicked() {
            self.dialog = Some(Dialog::Shortcuts);
        }
        let side = if self.right {
            t("sidebar.toLeft")
        } else {
            t("sidebar.toRight")
        };
        if menu::item(ui, side, None, true).clicked() {
            self.right = !self.right;
            prefs::set("sidebar_side", if self.right { "right" } else { "left" });
        }
        menu::separator(ui);
        if menu::item(ui, t("upd.check"), None, true).clicked() {
            self.check_updates = true;
        }
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let close = match &mut self.dialog {
            None => return,
            Some(Dialog::Picker(picker)) => picker.show(ctx),
            Some(Dialog::Editor(editor)) => editor.show(ctx),
            Some(Dialog::Shell { path, error, fresh }) => {
                shell(ctx, path, error, std::mem::take(fresh))
            }
            Some(Dialog::Shortcuts) => shortcuts::show(ctx),
        };
        if close {
            self.dialog = None;
        }
    }
}

/// El ejecutable que abren las terminales nuevas. Devuelve si hay que cerrar.
fn shell(ctx: &egui::Context, path: &mut String, error: &mut Option<String>, fresh: bool) -> bool {
    let mut done = false;
    let mut save = false;
    let closed = dialog::show(ctx, "shell", 500.0, Some(t("dlg.shell")), |ui| {
        dialog::text(ui, t("dlg.shellHelpSystem"));
        let field = ui.add(input::single(path, t("dlg.shellPlaceholder")));
        if fresh {
            field.request_focus();
        }
        if field.changed() {
            *error = None;
        }
        save |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if let Some(error) = error {
            ui.colored_label(DANGER.get(), error.as_str());
        }
        dialog::actions(ui, |ui| {
            save |= dialog::button(ui, t("us.save"), Kind::Primary, true).clicked();
            done |= dialog::button(ui, t("dlg.cancel"), Kind::Ghost, true).clicked();
        });
    });
    if save {
        let name = path.trim();
        if name.is_empty() || prefs::resolve_executable(name).is_some() {
            prefs::set("default_shell", name);
            done = true;
        } else {
            *error = Some(tv("m.ag.notFound", &[("command", name)]));
        }
    }
    closed || done
}
