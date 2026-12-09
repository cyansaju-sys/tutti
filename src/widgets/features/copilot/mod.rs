//! El diálogo de GitHub Copilot: encenderlo, iniciar y cerrar sesión.

use eframe::egui::{self, RichText, Stroke};

use crate::functions::ai::copilot::{Auth, Copilot};
use crate::i18n::{t, tv};
use crate::ui::dialog::{self, Kind};
use crate::ui::theme::{DANGER, LINE, TEXT, overlay};

/// Devuelve si hay que cerrarlo.
pub fn show(ctx: &egui::Context, copilot: &mut Copilot) -> bool {
    let mut done = false;
    let closed = dialog::show(ctx, "copilot", 460.0, Some(t("cp.title")), |ui| {
        dialog::text(ui, t("cp.help"));
        let mut enabled = copilot.enabled();
        let toggle = ui.scope(|ui| {
            // El tema deja los controles sin fondo: la casilla necesita que se le vea.
            let widgets = &mut ui.visuals_mut().widgets;
            for state in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
            ] {
                state.bg_fill = overlay(20);
                state.bg_stroke = Stroke::new(1.0, LINE.get());
            }
            ui.checkbox(&mut enabled, t("cp.enable"))
        });
        if toggle.inner.changed() {
            copilot.set_enabled(enabled);
            ui.ctx().request_repaint();
        }
        if copilot.enabled() {
            session(ui, copilot);
        }
        dialog::actions(ui, |ui| {
            done = dialog::button(ui, t("title.close"), Kind::Ghost, true).clicked();
        });
    });
    closed || done
}

fn session(ui: &mut egui::Ui, copilot: &mut Copilot) {
    let strong = |ui: &mut egui::Ui, text: String| {
        ui.label(RichText::new(text).size(13.0).color(TEXT.get()));
    };
    match copilot.auth().clone() {
        Auth::Starting => dialog::text(ui, t("cp.starting")),
        Auth::SignedOut => {
            dialog::text(ui, t("cp.signedOut"));
            if dialog::button(ui, t("cp.signIn"), Kind::Primary, true).clicked() {
                copilot.sign_in();
            }
        }
        Auth::Code { code, url, waiting } => {
            dialog::text(ui, tv("cp.code", &[("url", &url)]));
            ui.label(
                RichText::new(&code)
                    .monospace()
                    .size(20.0)
                    .color(TEXT.get()),
            );
            if dialog::button(ui, t("cp.open"), Kind::Primary, true).clicked() {
                ui.ctx().copy_text(code);
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                copilot.finish_sign_in();
            }
            if waiting {
                dialog::text(ui, t("cp.waiting"));
            }
        }
        Auth::SignedIn(user) => {
            strong(ui, tv("cp.account", &[("user", &user)]));
            dialog::text(ui, t("cp.keys"));
            if dialog::button(ui, t("cp.signOut"), Kind::Ghost, true).clicked() {
                copilot.sign_out();
            }
        }
        Auth::NoAccess(user) => {
            strong(ui, tv("cp.account", &[("user", &user)]));
            ui.colored_label(DANGER.get(), t("cp.noAccess"));
            if dialog::button(ui, t("cp.signOut"), Kind::Ghost, true).clicked() {
                copilot.sign_out();
            }
        }
        Auth::Failed(error) => {
            ui.colored_label(DANGER.get(), error);
            if dialog::button(ui, t("cp.retry"), Kind::Primary, true).clicked() {
                copilot.retry();
                ui.ctx().request_repaint();
            }
        }
    }
    if let Some(warning) = copilot.warning() {
        ui.colored_label(DANGER.get(), warning);
    }
}
