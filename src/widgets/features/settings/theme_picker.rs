//! Elegir el tema de color o la paleta de iconos: recorrer la lista enseña cada uno sin guardarlo.

use eframe::egui::{self, Align2, FontId, Image, Rect, Ui, pos2, vec2};

use crate::functions::system::prefs;
use crate::i18n::t;
use crate::ui::search_dialog::{self, Keys};
use crate::ui::theme::{self, ACCENT, ACCENT_BG, POP, TEXT};
use crate::ui::{dialog, icons};

const SAMPLES: [&str; 5] = ["a.ts", "a.json", "a.md", "a.css", "a.py"];

/// Qué se está eligiendo.
#[derive(Clone, Copy)]
pub enum Kind {
    Icons,
    /// El tema de color; lleva el acento del sistema, si se sigue.
    Colors(Option<[u8; 3]>),
}

impl Kind {
    fn len(self) -> usize {
        match self {
            Kind::Icons => icons::FLAVORS.len(),
            Kind::Colors(_) => theme::Pref::ALL.len(),
        }
    }

    /// El nombre de una opción en el idioma en uso.
    fn name(self, index: usize) -> &'static str {
        match self {
            Kind::Icons => t(&format!("icons.{}", icons::FLAVORS[index].0)),
            Kind::Colors(_) => t(&format!("theme.{}", theme::Pref::ALL[index].id())),
        }
    }

    fn current(self) -> usize {
        match self {
            Kind::Icons => icons::flavor(),
            Kind::Colors(_) => theme::Pref::ALL
                .iter()
                .position(|&p| p == theme::saved())
                .unwrap_or(0),
        }
    }

    fn paint(self, ctx: &egui::Context, index: usize) {
        match self {
            Kind::Icons => icons::set_flavor(index),
            Kind::Colors(accent) => theme::set(ctx, theme::Pref::ALL[index], accent),
        }
        ctx.request_repaint();
    }

    fn save(self, index: usize) {
        match self {
            Kind::Icons => prefs::set("icon_flavor", icons::FLAVORS[index].0),
            Kind::Colors(_) => prefs::set("theme", theme::Pref::ALL[index].id()),
        }
    }
}

pub struct Picker {
    kind: Kind,
    /// La que había al abrir: se recupera si se cierra sin elegir.
    saved: usize,
    /// La que se está enseñando.
    shown: usize,
    query: String,
    active: usize,
    fresh: bool,
}

impl Picker {
    pub fn new(kind: Kind) -> Self {
        let current = kind.current();
        Self {
            kind,
            saved: current,
            shown: current,
            query: String::new(),
            active: current,
            fresh: true,
        }
    }

    /// Devuelve si hay que cerrarlo.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let fresh = std::mem::take(&mut self.fresh);
        let keys = Keys::take(ctx);
        let hint = t(match self.kind {
            Kind::Icons => "dlg.searchIconTheme",
            Kind::Colors(_) => "dlg.searchTheme",
        });
        let mut query = std::mem::take(&mut self.query);
        let (picked, closed) =
            search_dialog::show(ctx, "theme-picker", hint, &mut query, |ui, query, field| {
                if fresh {
                    field.request_focus();
                }
                self.list(ui, query, keys)
            });
        self.query = query;
        if let Some(index) = picked {
            self.kind.paint(ctx, index);
            self.kind.save(index);
            return true;
        }
        // Mientras se recorre, se enseña la resaltada.
        let wanted = if closed { self.saved } else { self.active };
        if self.shown != wanted {
            self.shown = wanted;
            self.kind.paint(ctx, wanted);
        }
        closed
    }

    /// Las opciones que coinciden; devuelve la elegida.
    fn list(&mut self, ui: &mut Ui, query: &str, keys: Keys) -> Option<usize> {
        let query = query.trim().to_lowercase();
        let shown: Vec<usize> = (0..self.kind.len())
            .filter(|&i| self.kind.name(i).to_lowercase().contains(&query))
            .collect();
        if shown.is_empty() {
            dialog::text(ui, t("dlg.noThemeMatch"));
            return None;
        }
        let at = shown.iter().position(|&i| i == self.active);
        let at = at.map_or(0, |at| keys.step(at, shown.len()));
        self.active = shown[at];
        search_dialog::list(ui, |ui| {
            let mut picked = keys.enter.then_some(self.active);
            for &index in &shown {
                let response = self.row(ui, index);
                if response.hovered() && ui.input(|i| i.pointer.is_moving()) {
                    self.active = index;
                }
                if response.clicked() {
                    picked = Some(index);
                }
            }
            picked
        })
    }

    fn row(&self, ui: &mut Ui, flavor: usize) -> egui::Response {
        let (rect, response) = search_dialog::row(ui, Some(flavor == self.active));
        let icon = |ui: &mut Ui, x: f32, name: &str, folder: bool| {
            if let Some(source) = icons::source_in(flavor, name, folder, false, false) {
                let r = Rect::from_center_size(pos2(x, rect.center().y), vec2(16.0, 16.0));
                Image::new(source).paint_at(ui, r);
            }
        };
        match self.kind {
            Kind::Icons => icon(ui, rect.left() + search_dialog::ICON_X, "src", true),
            Kind::Colors(_) => {
                let behind = if flavor == self.active {
                    ACCENT_BG.get()
                } else {
                    POP.get()
                };
                mode_mark(
                    ui,
                    pos2(rect.left() + search_dialog::ICON_X, rect.center().y),
                    flavor,
                    behind,
                );
            }
        }
        ui.painter().text(
            pos2(rect.left() + search_dialog::TEXT_X, rect.center().y),
            Align2::LEFT_CENTER,
            self.kind.name(flavor),
            FontId::proportional(12.0),
            TEXT.get(),
        );
        let mut x = rect.right() - 16.0;
        if flavor == self.saved {
            let tag = ui.painter().text(
                pos2(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                t("dlg.current"),
                FontId::proportional(10.0),
                ACCENT.get(),
            );
            x = tag.left() - 16.0;
        } else {
            x -= 44.0;
        }
        if matches!(self.kind, Kind::Icons) {
            for name in SAMPLES.iter().rev() {
                icon(ui, x, name, false);
                x -= 22.0;
            }
        }
        response
    }
}

/// Luna (oscuro), sol (claro) o medio círculo (el del sistema).
fn mode_mark(ui: &Ui, c: egui::Pos2, index: usize, behind: egui::Color32) {
    let p = ui.painter();
    let color = ACCENT.get();
    let stroke = egui::Stroke::new(1.3, color);
    match theme::Pref::ALL[index] {
        theme::Pref::Dark => {
            p.circle_filled(c, 6.0, color);
            p.circle_filled(c + vec2(3.0, -2.5), 5.0, behind);
        }
        theme::Pref::Light => {
            p.circle_filled(c, 3.0, color);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let dir = vec2(a.cos(), a.sin());
                p.line_segment([c + dir * 5.0, c + dir * 7.0], stroke);
            }
        }
        theme::Pref::System => {
            p.circle_stroke(c, 6.0, stroke);
            let half = (0..=12).map(|i| {
                let a = std::f32::consts::FRAC_PI_2 * (i as f32 / 6.0 - 1.0);
                c + vec2(a.cos(), a.sin()) * 6.0
            });
            p.add(egui::Shape::convex_polygon(
                half.collect(),
                color,
                egui::Stroke::NONE,
            ));
        }
    }
}
