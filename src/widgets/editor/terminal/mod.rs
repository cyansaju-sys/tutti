use std::io::Read;
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Event, EventFilter, FontId, Id, Key, Modifiers, Pos2,
    Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::functions::ai::agents::Agent;
use crate::functions::chat::mentions;
use crate::functions::editor::problems::Problem;
use crate::functions::orchestra::launch::Launch;
use crate::functions::orchestra::session::Session;
use crate::functions::system::processes;
use crate::functions::{mcp, system::prefs};
use crate::i18n::t;
use crate::ui::palette;
use crate::ui::tab;
use crate::ui::theme;
use crate::ui::theme::{ACCENT, BG, DANGER, MUTED, TERMINAL, TERMINAL_BAR, TEXT, overlay};

const FONT_SIZE: f32 = 12.0;
const SCROLLBACK: usize = 5000;
const HEADER_HEIGHT: f32 = tab::BAR;
/// Hueco y esquinas de los paneles de la vista dividida.
const SPLIT_GAP: f32 = 2.0;
const SPLIT_RADIUS: f32 = 0.0;
const LIST_WIDTH: f32 = 150.0;
const LIST_MIN_WIDTH: f32 = 100.0;
const ROW_HEIGHT: f32 = tab::HEIGHT + 4.0;
/// Sin salida durante este tiempo, ya no trabaja.
const BUSY_QUIET: Duration = Duration::from_millis(1500);

/// Una sesión de shell: un pty, un emulador de terminal (vt100) y un hilo que lee la salida.
pub struct Terminal {
    /// Pantalla y entrada; el reparto de tareas usa una copia.
    session: Session,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    exited: Arc<AtomicBool>,
    size: (u16, u16),
    focus_next: bool,
    title: String,
    /// Nombre del shell (zsh, bash…) o del agente, para las pestañas.
    pub shell: String,
    /// Selección con el ratón: (ancla, extremo) en coordenadas de la pantalla visible (fila, columna).
    /// Extremos de la selección como (línea, columna). La línea es absoluta: 0 es la primera fila de
    /// la pantalla viva y el historial va en negativo, así sigue en su sitio al desplazarse.
    selection: Option<((i64, u16), (i64, u16))>,
    /// Líneas de historial vistas en el último dibujo: si crecen, el contenido subió y la selección con él.
    history_len: usize,
    /// Sin margen: el texto y sus fondos llegan hasta los bordes (los agentes).
    edge: bool,
    /// Esquinas redondeadas del fondo cuando va sin margen.
    pub corners: CornerRadius,
    /// Lo que sobra del último desplazamiento: menos de una línea, se suma al siguiente.
    scroll_rest: f32,
}

impl Terminal {
    pub fn spawn(ctx: &egui::Context, cwd: &Path, title: String) -> Result<Self, String> {
        let shell = prefs::shell();
        let name = Path::new(&shell)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| shell.clone());
        Self::run(ctx, cwd, title, CommandBuilder::new(shell), name)
    }

    /// Una sesión con un agente, con los argumentos y el entorno de `launch`.
    pub fn agent(
        ctx: &egui::Context,
        cwd: &Path,
        title: String,
        agent: &Agent,
        launch: &Launch,
    ) -> Result<Self, String> {
        let mut cmd = CommandBuilder::new(&agent.path);
        cmd.args(&launch.args);
        for (key, value) in &launch.env {
            cmd.env(key, value);
        }
        // Muchos se apoyan en programas de las carpetas del usuario (node, bun…).
        cmd.env("PATH", mcp::extended_path());
        let mut session = Self::run(ctx, cwd, title, cmd, agent.name.clone())?;
        session.edge = true;
        Ok(session)
    }

    /// Una sesión con ese programa; `name` es lo que se lee en su pestaña.
    fn run(
        ctx: &egui::Context,
        cwd: &Path,
        title: String,
        mut cmd: CommandBuilder,
        name: String,
    ) -> Result<Self, String> {
        let size = PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = native_pty_system()
            .openpty(size)
            .map_err(|e| e.to_string())?;

        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        let parser = vt100::Parser::new(
            NonZeroU16::new(24).unwrap(),
            NonZeroU16::new(80).unwrap(),
            SCROLLBACK,
        );
        let session = Session::new(parser, writer);
        let exited = Arc::new(AtomicBool::new(false));
        {
            let (session, exited, ctx) = (session.clone(), exited.clone(), ctx.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    session.received(&buf[..n]);
                    ctx.request_repaint();
                }
                exited.store(true, Ordering::Relaxed);
                ctx.request_repaint();
            });
        }

        Ok(Self {
            session,
            master: pair.master,
            child,
            exited,
            size: (24, 80),
            focus_next: true,
            title,
            shell: name,
            selection: None,
            history_len: 0,
            scroll_rest: 0.0,
            edge: false,
            corners: CornerRadius::ZERO,
        })
    }

    pub fn exited(&self) -> bool {
        self.exited.load(Ordering::Relaxed)
    }

    /// El código con el que terminó, si fue con error.
    pub fn failure(&mut self) -> Option<u32> {
        let status = self.child.wait().ok()?;
        (!status.success()).then(|| status.exit_code())
    }

    /// Está sacando texto ahora mismo.
    pub fn busy(&self) -> bool {
        self.session.busy_within(BUSY_QUIET)
    }

    /// La parte que se comparte con el reparto de tareas.
    pub fn session(&self) -> Session {
        self.session.clone()
    }

    pub fn focused(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(self.id()))
    }

    /// Toma el teclado al dibujarse.
    pub fn focus(&mut self) {
        self.focus_next = true;
    }

    /// No toma el teclado al dibujarse por primera vez.
    pub fn keep_focus_elsewhere(&mut self) {
        self.focus_next = false;
    }

    fn send(&mut self, bytes: &[u8]) {
        self.session.type_bytes(bytes);
        self.selection = None;
        if let Ok(mut p) = self.session.parser.lock() {
            p.screen_mut().set_scrollback(0); // al escribir, se vuelve al final
        }
    }

    /// Texto de la selección (sin espacios sobrantes al final de cada línea).
    fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection?;
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        let mut guard = self.session.parser.lock().ok()?;
        let screen = guard.screen_mut();
        let saved = screen.scrollback();
        let (_, cols) = self.size;
        let mut lines = Vec::new();
        for line_no in start.0..=end.0 {
            // Se muestra la línea en la fila 0 del historial (o en su fila, si es de la pantalla viva).
            let (offset, row) = if line_no < 0 {
                (line_no.unsigned_abs() as usize, 0)
            } else {
                (0, line_no as u16)
            };
            screen.set_scrollback(offset);
            let row_is = line_no;
            let from = if row_is == start.0 { start.1 } else { 0 };
            let to = if row_is == end.0 {
                end.1
            } else {
                cols.saturating_sub(1)
            };
            let mut line = String::new();
            for col in from..=to {
                match screen.cell(row, col) {
                    Some(c) if c.is_wide_continuation() => {}
                    Some(c) if c.has_contents() => line.push_str(c.contents()),
                    _ => line.push(' '),
                }
            }
            lines.push(line.trim_end().to_owned());
        }
        screen.set_scrollback(saved);
        let text = lines.join("\n");
        (!text.trim().is_empty()).then_some(text)
    }

    /// La salida nueva empuja líneas al historial: cada línea absoluta sube otras tantas.
    fn follow_output(&mut self, history: usize) {
        if history > self.history_len {
            let grown = (history - self.history_len) as i64;
            if let Some(((a_line, a_col), (b_line, b_col))) = self.selection {
                self.selection = Some(((a_line - grown, a_col), (b_line - grown, b_col)));
            }
        } else if history < self.history_len {
            self.selection = None; // se limpió el historial
        }
        self.history_len = history;
    }

    fn select_all(&mut self) {
        let (rows, cols) = self.size;
        let history = self.session.parser.lock().map_or(0, |mut p| {
            let screen = p.screen_mut();
            let saved = screen.scrollback();
            screen.set_scrollback(usize::MAX);
            let len = screen.scrollback();
            screen.set_scrollback(saved);
            len as i64
        });
        self.selection = Some((
            (-history, 0),
            (i64::from(rows.saturating_sub(1)), cols.saturating_sub(1)),
        ));
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        if (rows, cols) == self.size {
            return;
        }
        let (Some(r), Some(c)) = (NonZeroU16::new(rows), NonZeroU16::new(cols)) else {
            return;
        };
        self.size = (rows, cols);
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
        if let Ok(mut p) = self.session.parser.lock() {
            p.set_size(r, c);
        }
    }

    fn id(&self) -> Id {
        Id::unique(("term", self.title.as_str()))
    }

    /// Dibuja la terminal en todo el espacio disponible y le pasa el teclado si tiene el foco.
    pub fn ui(&mut self, ui: &mut Ui) {
        let font = FontId::monospace(FONT_SIZE);
        let probe = ui
            .painter()
            .layout_no_wrap("M".into(), font.clone(), TEXT.get());
        let (cell_w, cell_h) = (probe.size().x, probe.size().y.ceil());

        // Se reserva todo el espacio: así el panel recuerda la altura a la que se estira.
        let (outer, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        // El mismo margen (8 px) en los cuatro lados.
        let area = if self.edge {
            outer
        } else {
            Rect::from_min_max(outer.min + vec2(8.0, 8.0), outer.max - vec2(8.0, 8.0))
        };
        let cols = (area.width() / cell_w).floor().max(2.0) as u16;
        let rows = (area.height() / cell_h).floor().max(1.0) as u16;
        self.resize(rows, cols);

        // Sin el borde superior ni el inferior: ahí está el tirador que ajusta la altura del panel.
        let response = ui.interact(
            outer.shrink2(vec2(0.0, 5.0)),
            self.id(),
            Sense::click_and_drag(),
        );
        if response.clicked() || response.drag_started() || self.focus_next {
            response.request_focus();
            self.focus_next = false;
        }
        let (scrolled_by, history) = self
            .session
            .parser
            .lock()
            .map_or((0, self.history_len), |p| {
                (p.screen().scrollback() as i64, p.screen().scrollback_len())
            });
        self.follow_output(history);
        let cell_at = |p: Pos2| -> (u16, u16) {
            let col = ((p.x - area.left()) / cell_w)
                .floor()
                .clamp(0.0, (cols - 1) as f32);
            let row = ((p.y - area.top()) / cell_h)
                .floor()
                .clamp(0.0, (rows - 1) as f32);
            (row as u16, col as u16)
        };
        if let Some(p) = response.interact_pointer_pos() {
            if response.drag_started_by(egui::PointerButton::Primary) {
                let (row, col) = cell_at(p);
                let at = (i64::from(row) - scrolled_by, col);
                self.selection = Some((at, at));
            } else if response.dragged_by(egui::PointerButton::Primary) {
                // Al arrastrar fuera del área, el historial avanza para seguir seleccionando.
                let beyond = if p.y > area.bottom() {
                    -(p.y - area.bottom())
                } else if p.y < area.top() {
                    area.top() - p.y
                } else {
                    0.0
                };
                let shift = if beyond == 0.0 {
                    0
                } else {
                    self.drag_scroll(beyond, cell_h)
                };
                if let Some((anchor, _)) = self.selection {
                    // La selección usa líneas absolutas: el ancla no se mueve al desplazar.
                    let (row, col) = cell_at(p);
                    self.selection = Some((anchor, (i64::from(row) - scrolled_by - shift, col)));
                }
                if beyond != 0.0 {
                    ui.ctx().request_repaint();
                }
            } else if response.clicked_by(egui::PointerButton::Primary) {
                self.selection = None;
            }
        }
        // Menú del botón derecho: copiar, pegar y seleccionar todo (como la app anterior).
        let has_selection = self.selected_text().is_some();
        response.context_menu(|ui| {
            ui.set_width(170.0);
            if has_selection
                && crate::widgets::layout::menu::item(ui, "Copiar", None, true).clicked()
            {
                if let Some(text) = self.selected_text() {
                    ui.ctx().copy_text(text);
                }
                self.selection = None;
            }
            if crate::widgets::layout::menu::item(ui, "Pegar", None, true).clicked() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                self.focus_next = true;
            }
            crate::widgets::layout::menu::separator(ui);
            if crate::widgets::layout::menu::item(ui, "Seleccionar todo", None, true).clicked() {
                self.select_all();
                self.focus_next = true;
            }
        });
        let focused = response.has_focus();
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
            self.handle_input(ui);
        }
        let mut hover_link: Option<(u16, usize, usize)> = None;
        if response.hovered() {
            let at = response.hover_pos().map(cell_at);
            self.handle_scroll(ui, cell_h, at);
            // El enlace bajo el puntero se subraya; con Ctrl+clic se abre.
            if let Some((row, col)) = at
                && let Some((url, first, last)) = self.link_at(row, col)
            {
                hover_link = Some((row, first, last));
                egui::Tooltip::for_widget(&response)
                    .at_pointer()
                    .gap(12.0)
                    .width(320.0)
                    .show(|ui| {
                        ui.label(&url);
                        ui.label(
                            egui::RichText::new(t("term.openLink"))
                                .size(10.0)
                                .color(MUTED.get()),
                        );
                    });
                if ui.input(|i| i.modifiers.command) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if response.clicked_by(egui::PointerButton::Primary) {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        self.selection = None;
                    }
                }
            }
        }

        let Ok(mut guard) = self.session.parser.lock() else {
            return;
        };
        let screen = guard.screen_mut();
        let scrolled_by = screen.scrollback() as i64;
        let scrolled = scrolled_by > 0;
        let (cur_row, cur_col) = screen.cursor_position();
        let show_cursor = !screen.hide_cursor() && !scrolled;
        let painter = ui.painter_at(outer);
        let selection = self.selection;
        let edge = self.edge;
        let corners = self.corners;
        if edge {
            painter.rect_filled(outer, corners, TERMINAL.get());
        }

        let at = |row: u16, col: u16| -> Pos2 {
            pos2(
                area.left() + col as f32 * cell_w,
                area.top() + row as f32 * cell_h,
            )
        };

        for row in 0..rows {
            // Una «tirada» agrupa celdas contiguas con el mismo estilo para dibujarlas de una vez.
            let mut run = String::new();
            let mut run_start = 0u16;
            let mut run_style: Option<(Color32, Color32, bool)> = None;

            let flush = |run: &mut String,
                         start: u16,
                         style: Option<(Color32, Color32, bool)>,
                         end: u16| {
                let Some((fg, bg, underline)) = style else {
                    run.clear();
                    return;
                };
                let rect = Rect::from_min_max(at(row, start), at(row, end) + vec2(0.0, cell_h));
                if bg != TERMINAL.get() {
                    // Lo que sobra tras la última columna y fila toma su color: sin franjas.
                    let mut fill = rect;
                    if edge && end >= cols {
                        fill.max.x = outer.right();
                    }
                    if edge && row + 1 == rows {
                        fill.max.y = outer.bottom();
                    }
                    painter.rect_filled(fill, touching(fill, outer, corners), bg);
                }
                if !run.trim().is_empty() {
                    painter.text(rect.min, Align2::LEFT_TOP, run.as_str(), font.clone(), fg);
                }
                if underline {
                    painter.hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0, fg));
                }
                run.clear();
            };

            // En los agentes, las menciones se resaltan como en el chat.
            let mentioned = edge.then(|| {
                let text: Vec<char> = (0..cols)
                    .map(|col| match screen.cell(row, col) {
                        // La segunda mitad de un carácter ancho no corta la palabra.
                        Some(c) if c.is_wide_continuation() => '_',
                        Some(c) => c.contents().chars().next().unwrap_or(' '),
                        None => ' ',
                    })
                    .collect();
                mentions::columns(&text)
            });

            let mut col = 0u16;
            while col < cols {
                let Some(cell) = screen.cell(row, col) else {
                    break;
                };
                if cell.is_wide_continuation() {
                    col += 1;
                    continue;
                }
                let mut fg = convert(cell.fgcolor(), true);
                let mut bg = convert(cell.bgcolor(), false);
                if cell.bold() && matches!(cell.fgcolor(), vt100::Color::Default) {
                    fg = if theme::is_light() {
                        TEXT.get()
                    } else {
                        Color32::WHITE
                    };
                }
                if cell.dim() {
                    fg = fg.gamma_multiply(0.6);
                }
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if mentioned.as_ref().is_some_and(|m| m[usize::from(col)]) {
                    fg = ACCENT.get();
                    if bg == TERMINAL.get() {
                        bg = fg.gamma_multiply(0.15);
                    }
                }
                if let Some((a, b)) = selection {
                    let (start, end) = if a <= b { (a, b) } else { (b, a) };
                    if (i64::from(row) - scrolled_by, col) >= start
                        && (i64::from(row) - scrolled_by, col) <= end
                    {
                        bg = palette::current().selection;
                    }
                }
                let style = (fg, bg, cell.underline());
                let text = cell.contents();
                let width = if cell.is_wide() { 2 } else { 1 };
                let simple = text.chars().count() <= 1 && text.is_ascii() && width == 1;

                if !simple || run_style != Some(style) {
                    flush(&mut run, run_start, run_style, col);
                    run_style = None;
                }
                if simple {
                    if run_style.is_none() {
                        run_style = Some(style);
                        run_start = col;
                    }
                    run.push(if text.is_empty() {
                        ' '
                    } else {
                        text.chars().next().unwrap()
                    });
                } else {
                    // Caracteres anchos o no ASCII: se dibujan solos, en su columna exacta.
                    let mut one = text.to_owned();
                    flush(&mut one, col, Some(style), col + width);
                }
                col += width;
            }
            flush(&mut run, run_start, run_style, col);
        }

        if show_cursor {
            let origin = at(cur_row, cur_col);
            if focused {
                // Cursor de barra de 2 px que parpadea.
                let blink = ui.input(|i| ((i.time / 0.53) as u64).is_multiple_of(2));
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(265));
                if blink {
                    let bar = Rect::from_min_size(origin + vec2(0.0, 1.0), vec2(2.0, cell_h - 2.0));
                    painter.rect_filled(bar, 0.0, ACCENT.get());
                }
            } else {
                let r = Rect::from_min_size(origin, vec2(cell_w, cell_h));
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(1.0, MUTED.get()),
                    egui::StrokeKind::Inside,
                );
            }
        }
        // Enlace bajo el puntero: subrayado de toda su extensión.
        if let Some((row, first, last)) = hover_link {
            let start = at(row, first as u16);
            let end = at(row, last as u16 + 1);
            painter.hline(
                start.x..=end.x,
                start.y + cell_h - 1.0,
                Stroke::new(1.0, ACCENT.get()),
            );
        }
        if scrolled {
            painter.text(
                outer.right_top() + vec2(-16.0, 8.0),
                Align2::RIGHT_TOP,
                "↑ historial",
                FontId::proportional(11.0),
                MUTED.get(),
            );
        }
        let bar = Id::unique(("term-scrollbar", self.title.as_str()));
        Self::scrollbar(ui, outer, screen, bar, self.size.0, response.hovered());
    }

    /// La barra vertical del historial: se ve el tramo que se está mirando y se arrastra.
    /// Devuelve si se movió con el ratón (y entonces la selección ya no vale).
    fn scrollbar(
        ui: &Ui,
        outer: Rect,
        screen: &mut vt100::Screen,
        id: Id,
        rows: u16,
        hovered: bool,
    ) -> bool {
        if screen.alternate_screen() {
            return false;
        }
        let offset = screen.scrollback();
        screen.set_scrollback(usize::MAX);
        let max = screen.scrollback();
        screen.set_scrollback(offset);
        if max == 0 {
            return false;
        }
        let track = Rect::from_min_max(
            pos2(outer.right() - 9.0, outer.top() + 6.0),
            pos2(outer.right() - 3.0, outer.bottom() - 6.0),
        );
        let hit = Rect::from_min_max(pos2(track.left() - 5.0, track.top()), track.right_bottom());
        let bar = ui.interact(hit, id, Sense::click_and_drag());
        let rows = f32::from(rows);
        let thumb_h = (track.height() * rows / (rows + max as f32)).clamp(24.0, track.height());
        let travel = (track.height() - thumb_h).max(1.0);
        let mut offset = offset;
        let mut moved = false;
        if let Some(p) = bar.interact_pointer_pos()
            && (bar.dragged() || bar.clicked())
        {
            let along = ((p.y - track.top() - thumb_h / 2.0) / travel).clamp(0.0, 1.0);
            offset = ((1.0 - along) * max as f32).round() as usize;
            screen.set_scrollback(offset);
            moved = true;
            ui.ctx().request_repaint();
        }
        let top = track.top() + travel * (1.0 - offset as f32 / max as f32);
        let strength = if bar.dragged() || bar.hovered() {
            0.7
        } else if hovered || offset > 0 {
            0.4
        } else {
            0.2
        };
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(track.left(), top), vec2(track.width(), thumb_h)),
            3.0,
            MUTED.get().gamma_multiply(strength),
        );
        moved
    }

    /// La rueda: por el historial; en una aplicación de pantalla completa, para ella (rueda del ratón
    /// si lo pidió y, si no, flechas, como hacen las terminales).
    fn handle_scroll(&mut self, ui: &Ui, cell_h: f32, at: Option<(u16, u16)>) {
        let delta = ui.input(|i| i.smooth_scroll_delta.y);
        if delta == 0.0 {
            return;
        }
        // Un gesto suave da fracciones de línea: se acumulan en vez de perderse al redondear.
        self.scroll_rest += delta;
        let lines = (self.scroll_rest / cell_h).trunc();
        if lines == 0.0 {
            return;
        }
        self.scroll_rest -= lines * cell_h;
        let lines = lines as i64;
        let Ok(mut p) = self.session.parser.lock() else {
            return;
        };
        let screen = p.screen_mut();
        if !screen.alternate_screen() {
            let now = screen.scrollback() as i64;
            screen.set_scrollback((now + lines).max(0) as usize);
            return;
        }
        let mode = screen.mouse_protocol_mode();
        let encoding = screen.mouse_protocol_encoding();
        let app_cursor = screen.application_cursor();
        drop(p);
        let up = lines > 0;
        let mut bytes = Vec::new();
        for _ in 0..lines.unsigned_abs().min(20) {
            if mode != vt100::MouseProtocolMode::None {
                let (row, col) = at.unwrap_or((0, 0));
                let button = if up { 64 } else { 65 };
                bytes.extend(wheel(button, col, row, encoding));
            } else {
                let prefix = if app_cursor { "\x1bO" } else { "\x1b[" };
                bytes.extend(format!("{prefix}{}", if up { 'A' } else { 'B' }).bytes());
            }
        }
        self.send(&bytes);
    }

    /// Enlace `http(s)://` que cubre la celda indicada de la pantalla visible.
    fn link_at(&self, row: u16, col: u16) -> Option<(String, usize, usize)> {
        let guard = self.session.parser.lock().ok()?;
        let screen = guard.screen();
        let cells: Vec<char> = (0..self.size.1)
            .map(|c| {
                screen
                    .cell(row, c)
                    .and_then(|cell| cell.contents().chars().next())
                    .filter(|ch| !ch.is_whitespace())
                    .unwrap_or(' ')
            })
            .collect();
        let col = usize::from(col);
        if cells.get(col).is_none_or(|c| *c == ' ') {
            return None;
        }
        let mut from = col;
        while from > 0 && cells[from - 1] != ' ' {
            from -= 1;
        }
        let mut to = col;
        while to + 1 < cells.len() && cells[to + 1] != ' ' {
            to += 1;
        }
        let token: String = cells[from..=to].iter().collect();
        // Último inicio de enlace que queda a la izquierda (o justo en) la celda.
        let start = ["https://", "http://"]
            .iter()
            .flat_map(|p| token.match_indices(p).map(|(i, _)| i))
            .filter(|i| token[..*i].chars().count() <= col - from)
            .max()?;
        let url =
            token[start..].trim_end_matches(['.', ',', ';', ':', ')', ']', '}', '\'', '"', '>']);
        let first = from + token[..start].chars().count();
        let last = first + url.chars().count() - 1;
        (url.len() > "https://".len() && col <= last).then(|| (url.to_owned(), first, last))
    }

    /// Desplaza el historial mientras se arrastra la selección fuera del área (`beyond` > 0 hacia
    /// arriba). Devuelve cuántas filas se movió el contenido en pantalla (positivo = hacia abajo).
    fn drag_scroll(&mut self, beyond: f32, cell_h: f32) -> i64 {
        let step = ((beyond.abs() / cell_h).ceil() as i64).clamp(1, 4);
        let lines = if beyond > 0.0 { step } else { -step };
        let Ok(mut p) = self.session.parser.lock() else {
            return 0;
        };
        let screen = p.screen_mut();
        if screen.alternate_screen() {
            return 0;
        }
        let before = screen.scrollback() as i64;
        screen.set_scrollback((before + lines).max(0) as usize);
        screen.scrollback() as i64 - before
    }

    /// Mayús+Re Pág / Av Pág: una pantalla del historial.
    fn scroll_page(&mut self, up: bool) {
        let rows = i64::from(self.size.0.saturating_sub(1).max(1));
        if let Ok(mut p) = self.session.parser.lock() {
            let screen = p.screen_mut();
            if screen.alternate_screen() {
                return;
            }
            let now = screen.scrollback() as i64;
            screen.set_scrollback((now + if up { rows } else { -rows }).max(0) as usize);
        }
    }

    fn handle_input(&mut self, ui: &Ui) {
        let events = ui.input(|i| i.events.clone());
        let (app_cursor, bracketed) = self
            .session
            .parser
            .lock()
            .map(|p| {
                (
                    p.screen().application_cursor(),
                    p.screen().bracketed_paste(),
                )
            })
            .unwrap_or_default();

        for event in events {
            match event {
                Event::Text(text) => self.send(text.as_bytes()),
                Event::Paste(text) => {
                    if bracketed {
                        self.send(format!("\x1b[200~{text}\x1b[201~").as_bytes());
                    } else {
                        self.send(text.as_bytes());
                    }
                }
                // egui convierte Ctrl+C / Ctrl+X en estos eventos: en una terminal son teclas de control.
                Event::Copy => match self.selected_text() {
                    // Con texto seleccionado, Ctrl+C copia; si no, sigue siendo «interrumpir».
                    Some(text) => {
                        ui.ctx().copy_text(text);
                        self.selection = None;
                    }
                    None => self.send(&[0x03]),
                },
                Event::Cut => self.send(&[0x18]),
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if key == Key::C && modifiers.ctrl && modifiers.shift {
                        if let Some(text) = self.selected_text() {
                            ui.ctx().copy_text(text);
                            self.selection = None;
                        }
                        continue;
                    }
                    if modifiers.shift && matches!(key, Key::PageUp | Key::PageDown) {
                        let alt = self
                            .session
                            .parser
                            .lock()
                            .is_ok_and(|p| p.screen().alternate_screen());
                        if !alt {
                            self.scroll_page(key == Key::PageUp);
                            continue;
                        }
                    }
                    if let Some(bytes) = key_bytes(key, modifiers, app_cursor) {
                        self.send(&bytes);
                    }
                }
                _ => {}
            }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if let Some(pid) = self.child.process_id() {
            processes::end_session(pid);
        }
        let _ = self.child.kill();
    }
}

/// El aviso de la rueda del ratón (`button` 64 arriba, 65 abajo) en la celda `col`, `row`.
fn wheel(button: u8, col: u16, row: u16, encoding: vt100::MouseProtocolEncoding) -> Vec<u8> {
    let (x, y) = (u32::from(col) + 1, u32::from(row) + 1);
    if encoding == vt100::MouseProtocolEncoding::Sgr {
        return format!("\x1b[<{button};{x};{y}M").into_bytes();
    }
    // El formato antiguo guarda cada número en un byte: no pasa de la columna 223.
    let byte = |n: u32| (32 + n).min(255) as u8;
    vec![0x1b, b'[', b'M', 32 + button, byte(x), byte(y)]
}

/// De las esquinas de `outer`, las que `rect` cubre: así un fondo de color no las vuelve rectas.
fn touching(rect: Rect, outer: Rect, corners: CornerRadius) -> CornerRadius {
    let left = rect.left() <= outer.left() + 0.5;
    let right = rect.right() >= outer.right() - 0.5;
    let top = rect.top() <= outer.top() + 0.5;
    let bottom = rect.bottom() >= outer.bottom() - 0.5;
    let keep = |on: bool, radius: u8| if on { radius } else { 0 };
    CornerRadius {
        nw: keep(left && top, corners.nw),
        ne: keep(right && top, corners.ne),
        sw: keep(left && bottom, corners.sw),
        se: keep(right && bottom, corners.se),
    }
}

/// Teclas que no llegan como texto: control, edición y navegación.
fn key_bytes(key: Key, m: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let csi = |s: &str| Some(format!("\x1b[{s}").into_bytes());
    let arrow = |c: char| {
        let prefix = if app_cursor { "\x1bO" } else { "\x1b[" };
        Some(format!("{prefix}{c}").into_bytes())
    };
    if m.ctrl && !m.alt {
        if let Some(letter) = key.name().chars().next().filter(|_| key.name().len() == 1)
            && letter.is_ascii_alphabetic()
        {
            return Some(vec![letter.to_ascii_uppercase() as u8 - b'A' + 1]);
        }
        match key {
            Key::Space => return Some(vec![0]),
            Key::OpenBracket => return Some(vec![0x1b]),
            Key::Backslash => return Some(vec![0x1c]),
            Key::CloseBracket => return Some(vec![0x1d]),
            _ => {}
        }
    }
    match key {
        Key::Enter => Some(b"\r".to_vec()),
        Key::Backspace => Some(vec![0x7f]),
        Key::Tab => {
            if m.shift {
                csi("Z")
            } else {
                Some(b"\t".to_vec())
            }
        }
        Key::Escape => Some(vec![0x1b]),
        Key::ArrowUp => arrow('A'),
        Key::ArrowDown => arrow('B'),
        Key::ArrowRight => arrow('C'),
        Key::ArrowLeft => arrow('D'),
        Key::Home => csi("H"),
        Key::End => csi("F"),
        Key::Insert => csi("2~"),
        Key::Delete => csi("3~"),
        Key::PageUp => csi("5~"),
        Key::PageDown => csi("6~"),
        Key::F1 => Some(b"\x1bOP".to_vec()),
        Key::F2 => Some(b"\x1bOQ".to_vec()),
        Key::F3 => Some(b"\x1bOR".to_vec()),
        Key::F4 => Some(b"\x1bOS".to_vec()),
        Key::F5 => csi("15~"),
        Key::F6 => csi("17~"),
        Key::F7 => csi("18~"),
        Key::F8 => csi("19~"),
        Key::F9 => csi("20~"),
        Key::F10 => csi("21~"),
        Key::F11 => csi("23~"),
        Key::F12 => csi("24~"),
        _ => None,
    }
}

/// Paleta ANSI con los tonos de la app (los 16 primeros) y el cubo de 256 colores estándar.
fn convert(color: vt100::Color, foreground: bool) -> Color32 {
    match color {
        vt100::Color::Default => {
            if foreground {
                TEXT.get()
            } else {
                TERMINAL.get()
            }
        }
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(i) => indexed(i),
    }
}

fn indexed(i: u8) -> Color32 {
    const ANSI: [(u8, u8, u8); 16] = [
        (0x1b, 0x1e, 0x2a),
        (0xff, 0x6b, 0x81),
        (0x7e, 0xe0, 0xa1),
        (0xe2, 0xc0, 0x8d),
        (0x7f, 0xb0, 0xf0),
        (0xc7, 0x92, 0xea),
        (0x4c, 0xc9, 0xb0),
        (0xc8, 0xcc, 0xd8),
        (0x54, 0x5b, 0x70),
        (0xff, 0x8a, 0x9b),
        (0x9a, 0xf0, 0xb8),
        (0xf0, 0xd2, 0xa4),
        (0x9c, 0xc4, 0xf8),
        (0xd8, 0xaa, 0xf2),
        (0x70, 0xdc, 0xc8),
        (0xe6, 0xe8, 0xef),
    ];
    // Los 16 básicos del tema claro de la app anterior.
    const ANSI_LIGHT: [(u8, u8, u8); 16] = [
        (0x27, 0x2c, 0x3b),
        (0xc9, 0x2c, 0x47),
        (0x17, 0x80, 0x3f),
        (0x8f, 0x5f, 0x00),
        (0x1f, 0x5f, 0xd1),
        (0x82, 0x50, 0xdf),
        (0x0f, 0x7f, 0x6f),
        (0x64, 0x6a, 0x80),
        (0x64, 0x6a, 0x80),
        (0xe0, 0x45, 0x5f),
        (0x1f, 0x9a, 0x4d),
        (0xa8, 0x70, 0x00),
        (0x3a, 0x74, 0xe0),
        (0x9a, 0x66, 0xea),
        (0x1a, 0x98, 0x86),
        (0x8a, 0x90, 0xa6),
    ];
    match i {
        0..=15 => {
            let table = if theme::is_light() {
                &ANSI_LIGHT
            } else {
                &ANSI
            };
            let (r, g, b) = table[i as usize];
            Color32::from_rgb(r, g, b)
        }
        16..=231 => {
            let n = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(level(n / 36), level((n / 6) % 6), level(n % 6))
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
    }
}

/// La lista de problemas; pulsar uno devuelve su archivo.
fn problem_list(ui: &mut Ui, rect: Rect, cwd: &Path, problems: &[Problem]) -> Option<PathBuf> {
    let mut opened = None;
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(6.0)), |ui| {
        if problems.is_empty() {
            ui.label(
                egui::RichText::new(t("pb.none"))
                    .size(11.0)
                    .color(MUTED.get()),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("problems")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for p in problems {
                    let file = p.path.strip_prefix(cwd).unwrap_or(&p.path).display();
                    let line = p.line.map(|n| format!(" [Ln {n}]")).unwrap_or_default();
                    let kind = if p.warning { "Aviso" } else { "Error" };
                    let text = format!("{kind} · {file} — {}{line}", p.message);
                    if crate::widgets::layout::menu::item(ui, &text, None, true).clicked() {
                        opened = Some(p.path.clone());
                    }
                }
            });
    });
    opened
}

/// Panel inferior con varias terminales en pestañas.
#[derive(Default)]
pub struct Terminals {
    items: Vec<Terminal>,
    active: usize,
    counter: usize,
    pub open: bool,
    /// Panel maximizado (ocupa todo el alto de la zona de trabajo).
    pub maximized: bool,
    /// Ancho de la lista de terminales elegido arrastrando su borde.
    list_width: Option<f32>,
    error: Option<String>,
    /// Se está viendo la pestaña «Problemas» en vez de la terminal.
    show_problems: bool,
    /// Título de la terminal que se ve a la izquierda de la activa (vista dividida).
    split: Option<String>,
    /// Qué parte del ancho ocupa la terminal de la izquierda al dividir; se cambia arrastrando el borde.
    split_ratio: Option<f32>,
}

impl Terminals {
    pub fn add(&mut self, ctx: &egui::Context, cwd: &Path) {
        self.counter += 1;
        match Terminal::spawn(ctx, cwd, format!("Terminal {}", self.counter)) {
            Ok(t) => {
                self.items.push(t);
                self.active = self.items.len() - 1;
                self.open = true;
                self.error = None;
                self.show_problems = false;
            }
            Err(e) => {
                self.error = Some(format!("No se pudo abrir la terminal: {e}"));
                self.open = true;
            }
        }
    }

    /// El lugar de la terminal que va dividida junto a la activa, si sigue abierta.
    fn second(&self) -> Option<usize> {
        let title = self.split.as_ref()?;
        self.items
            .iter()
            .position(|t| &t.title == title)
            .filter(|&at| at != self.active)
    }

    /// Abre otra terminal junto a la activa: las dos se ven a la vez.
    pub fn split(&mut self, ctx: &egui::Context, cwd: &Path) {
        let previous = self.active;
        let title = self.items.get(previous).map(|t| t.title.clone());
        let before = self.items.len();
        self.add(ctx, cwd);
        if self.items.len() > before {
            self.split = title;
            // La nueva va justo detrás de la que se divide: en la lista se ven unidas.
            let at = (previous + 1).min(before);
            let new = self.items.remove(before);
            self.items.insert(at, new);
            self.active = at;
        }
    }

    /// Muestra u oculta el panel; las sesiones siguen vivas mientras está oculto.
    pub fn toggle(&mut self, ctx: &egui::Context, cwd: &Path) {
        if self.open && !self.show_problems {
            self.open = false;
        } else if self.items.is_empty() {
            self.add(ctx, cwd);
        } else {
            self.open = true;
            self.show_problems = false;
        }
    }

    /// Cierra todas las sesiones (al soltarlas se mata su proceso) y el panel.
    pub fn close_all(&mut self) {
        self.items.clear();
        self.split = None;
        self.active = 0;
        self.open = false;
    }

    /// ¿Hay alguna sesión abierta?
    pub fn any(&self) -> bool {
        !self.items.is_empty()
    }

    /// Abre la pestaña «Problemas»; si ya se ve, vuelve a la terminal o cierra el panel.
    pub fn toggle_problems(&mut self) {
        if self.open && self.show_problems {
            self.show_problems = false;
            self.open = !self.items.is_empty();
        } else {
            self.show_problems = true;
            self.open = true;
        }
    }

    /// ¿El teclado lo tiene la terminal que se ve?
    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        self.open
            && !self.show_problems
            && self
                .items
                .iter()
                .enumerate()
                .any(|(at, t)| (at == self.active || Some(at) == self.second()) && t.focused(ctx))
    }

    /// Devuelve el archivo del problema pulsado.
    pub fn ui(&mut self, ui: &mut Ui, cwd: &Path, problems: &[Problem]) -> Option<PathBuf> {
        // Las sesiones cuyo shell terminó se cierran solas; si fue con error, se avisa.
        let mut i = 0;
        while i < self.items.len() {
            if self.items[i].exited() {
                let mut t = self.items.remove(i);
                if let Ok(status) = t.child.wait()
                    && !status.success()
                {
                    self.error = Some(format!(
                        "«{}» terminó con código {}",
                        t.shell,
                        status.exit_code()
                    ));
                }
            } else {
                i += 1;
            }
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
        if self.items.is_empty() && self.error.is_none() && !self.show_problems {
            self.open = false;
            return None;
        }

        let (full, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_HEIGHT));
        let body = Rect::from_min_max(pos2(full.left(), header.bottom()), full.max);

        ui.painter()
            .rect_filled(header, tab::CARD_TOP, TERMINAL_BAR.get());
        self.header(ui, header, cwd);
        if self.show_problems {
            return problem_list(ui, body, cwd, problems);
        }

        // Con más de una terminal aparece la lista a la derecha, como en VS Code.
        let list_width = if self.items.len() > 1 {
            let max = (body.width() / 2.0).max(LIST_MIN_WIDTH);
            self.list_width
                .unwrap_or(LIST_WIDTH)
                .clamp(LIST_MIN_WIDTH, max)
        } else {
            0.0
        };
        let term_rect =
            Rect::from_min_max(body.min, pos2(body.right() - list_width, body.bottom()));
        if list_width > 0.0 {
            let list = Rect::from_min_max(pos2(term_rect.right(), body.top()), body.max);
            self.list(ui, list);
            // Una sombra suave separa las terminales de su lista.
            edge_shadow(ui.painter(), term_rect.right(), body.y_range());
        }

        if let Some(error) = &self.error {
            ui.painter().text(
                term_rect.left_top() + vec2(14.0, 10.0),
                Align2::LEFT_TOP,
                error,
                FontId::proportional(12.0),
                DANGER.get(),
            );
        }
        match self.second() {
            Some(left) => {
                // Dos tarjetas lado a lado, con un hueco entre ellas, como el resto de paneles.
                let ratio = self.split_ratio.unwrap_or(0.5).clamp(0.15, 0.85);
                let half = ((term_rect.width() - SPLIT_GAP) * ratio).floor();
                let first = Rect::from_min_size(term_rect.min, vec2(half, term_rect.height()));
                let second = Rect::from_min_max(
                    pos2(first.right() + SPLIT_GAP, term_rect.top()),
                    term_rect.max,
                );
                ui.painter().rect_filled(term_rect, 0.0, BG.get());
                for card in [first, second] {
                    ui.painter().rect_filled(card, SPLIT_RADIUS, TERMINAL.get());
                }
                if let Ok([a, b]) = self.items.get_disjoint_mut([left, self.active]) {
                    ui.scope_builder(UiBuilder::new().max_rect(first), |ui| a.ui(ui));
                    ui.scope_builder(UiBuilder::new().max_rect(second), |ui| b.ui(ui));
                }
                // El hueco entre las dos se arrastra para repartir el ancho.
                let grip = Rect::from_center_size(
                    pos2(first.right() + SPLIT_GAP / 2.0, term_rect.center().y),
                    vec2(SPLIT_GAP + 4.0, term_rect.height()),
                );
                let drag = ui.interact(grip, Id::unique("term-split-resize"), Sense::drag());
                if drag.hovered() || drag.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                if let Some(pointer) = drag.interact_pointer_pos() {
                    let ratio = (pointer.x - term_rect.left()) / term_rect.width();
                    self.split_ratio = Some(ratio.clamp(0.15, 0.85));
                }
                if let Ok([a, b]) = self.items.get_disjoint_mut([left, self.active]) {
                    ui.scope_builder(UiBuilder::new().max_rect(first), |ui| a.ui(ui));
                    ui.scope_builder(UiBuilder::new().max_rect(second), |ui| b.ui(ui));
                }
            }
            None => {
                self.split = None;
                if let Some(t) = self.items.get_mut(self.active) {
                    ui.scope_builder(UiBuilder::new().max_rect(term_rect), |ui| t.ui(ui));
                }
            }
        }

        // Va al final para quedar por encima de la terminal y de la lista.
        if list_width > 0.0 {
            let edge = Rect::from_center_size(
                pos2(term_rect.right(), body.center().y),
                vec2(6.0, body.height()),
            );
            let response = ui.interact(edge, Id::unique("term-list-resize"), Sense::drag());
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if let Some(pointer) = response.interact_pointer_pos() {
                self.list_width = Some(body.right() - pointer.x);
            }
        }
        None
    }

    /// Cabecera: «Problemas | Terminal» a la izquierda; shell activo, «+» y cerrar a la derecha.
    fn header(&mut self, ui: &mut Ui, rect: Rect, cwd: &Path) {
        // Selector de pestañas del panel.
        tab::bar(ui.painter(), rect, tab::CARD_TOP);
        let font = FontId::proportional(12.0);
        let measure = |ui: &Ui, text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font.clone(), TEXT.get())
                .size()
                .x
        };
        let mut x = rect.left();
        let mut pick = None;
        let mut strip = tab::Strip::default();
        for (label, is_problems) in [("Problemas", true), ("Terminal", false)] {
            let size = vec2(measure(ui, label) + 28.0, tab::HEIGHT);
            let area = Rect::from_min_size(pos2(x, rect.bottom() - size.y), size);
            x = area.right();
            let response = ui.interact(area, Id::unique(("panel-tab", label)), Sense::click());
            let active = self.show_problems == is_problems;
            strip.paint(
                ui.painter(),
                area,
                TERMINAL.get(),
                active,
                response.hovered(),
            );
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                label,
                font.clone(),
                if active || response.hovered() {
                    TEXT.get()
                } else {
                    MUTED.get()
                },
            );
            if response.clicked() {
                pick = Some(is_problems);
            }
        }
        match pick {
            Some(true) => self.show_problems = true,
            Some(false) if self.items.is_empty() => self.add(ui.ctx(), cwd),
            Some(false) => self.show_problems = false,
            None => {}
        }

        // Acciones a la derecha, de fuera adentro.
        let x = std::cell::Cell::new(rect.right() - 10.0);
        let button =
            |ui: &mut Ui, id: &str, tip: &str, paint: &dyn Fn(&egui::Painter, Pos2, Color32)| {
                let r =
                    Rect::from_center_size(pos2(x.get() - 11.0, rect.center().y), vec2(22.0, 22.0));
                x.set(x.get() - 30.0);
                let response = ui.interact(r, Id::unique(("term-header", id)), Sense::click());
                let color = if response.hovered() {
                    ui.painter().rect_filled(r, 4.0, overlay(26));
                    TEXT.get()
                } else {
                    MUTED.get()
                };
                paint(ui.painter(), r.center(), color);
                response.on_hover_text(tip).clicked()
            };
        // Línea fina que separa los grupos de la cabecera.
        let separator = |ui: &mut Ui| {
            let sx = x.get() + 4.0;
            ui.painter().vline(
                sx,
                (rect.center().y - 8.0)..=(rect.center().y + 8.0),
                Stroke::new(1.0, overlay(40)),
            );
            x.set(x.get() - 8.0);
        };
        if button(
            ui,
            "close",
            "Cerrar el panel (cierra todos los terminales)",
            &|p, c, col| {
                let s = Stroke::new(1.3, col);
                p.line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], s);
                p.line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], s);
            },
        ) {
            self.items.clear(); // al soltarse, cada sesión mata su shell
            self.split = None;
            self.error = None;
            self.maximized = false;
            self.open = false;
        }
        let maximized = self.maximized;
        if button(
            ui,
            "maximize",
            if maximized {
                "Restaurar tamaño"
            } else {
                "Maximizar panel"
            },
            &|p, c, col| crate::ui::glyphs::expand(p, c, maximized, col),
        ) {
            self.maximized = !self.maximized;
        }
        separator(ui);
        if button(ui, "new", "Nuevo terminal", &|p, c, col| {
            let s = Stroke::new(1.3, col);
            p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], s);
            p.line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], s);
        }) {
            self.add(ui.ctx(), cwd);
        }
        if button(ui, "split", t("term.split"), &|p, c, col| {
            let s = Stroke::new(1.2, col);
            p.rect_stroke(
                Rect::from_center_size(c, vec2(12.0, 10.0)),
                1.5,
                s,
                egui::StrokeKind::Inside,
            );
            p.vline(c.x, (c.y - 5.0)..=(c.y + 5.0), s);
        }) {
            self.split(ui.ctx(), cwd);
        }
        if let Some(t) = self.items.get(self.active) {
            let label = ui
                .painter()
                .layout_no_wrap(t.shell.clone(), font, TEXT.get());
            let right = x.get() - 2.0;
            let left = right - label.size().x;
            ui.painter().galley(
                pos2(left, rect.center().y - label.size().y / 2.0),
                label,
                TEXT.get(),
            );
            terminal_icon(
                ui.painter(),
                pos2(left - 14.0, rect.center().y),
                MUTED.get(),
            );
        }
    }

    /// Lista vertical de terminales (icono + nombre del shell), con «×» al pasar el ratón.
    fn list(&mut self, ui: &mut Ui, rect: Rect) {
        let mut select = None;
        let mut close = None;
        let second = self.second();
        // De las dos divididas, la del teclado es la marcada.
        let current = match second {
            Some(other) if self.items[other].focused(ui.ctx()) => other,
            _ => self.active,
        };
        for (i, t) in self.items.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(rect.left() + 1.0, rect.top() + 4.0 + i as f32 * ROW_HEIGHT),
                vec2(rect.width() - 1.0, ROW_HEIGHT),
            );
            let response = ui.interact(row, Id::unique(("term-row", i)), Sense::click());
            let pill = row.shrink2(vec2(6.0, 2.0));
            let shown = i == self.active || Some(i) == second;
            tab::list_row(ui.painter(), pill, i == current, response.hovered());
            terminal_icon(
                ui.painter(),
                pos2(row.left() + 20.0, row.center().y),
                MUTED.get(),
            );
            ui.painter().text(
                pos2(row.left() + 34.0, row.center().y),
                Align2::LEFT_CENTER,
                &t.shell,
                FontId::proportional(12.0),
                if shown { TEXT.get() } else { MUTED.get() },
            );
            let x_rect =
                Rect::from_center_size(pos2(row.right() - 20.0, row.center().y), vec2(16.0, 16.0));
            let x_response = ui.interact(x_rect, Id::unique(("term-row-close", i)), Sense::click());
            if response.hovered() {
                let s = Stroke::new(
                    1.2,
                    if x_response.hovered() {
                        DANGER.get()
                    } else {
                        MUTED.get()
                    },
                );
                let c = x_rect.center();
                ui.painter()
                    .line_segment([c + vec2(-3.0, -3.0), c + vec2(3.0, 3.0)], s);
                ui.painter()
                    .line_segment([c + vec2(-3.0, 3.0), c + vec2(3.0, -3.0)], s);
            }
            if x_response.clicked() {
                close = Some(i);
            } else if response.clicked() {
                select = Some(i);
            }
        }
        if let Some(i) = select {
            // Elegir la que estaba a la izquierda las intercambia; otra ocupa el lugar de la activa.
            if second == Some(i) {
                self.split = self.items.get(self.active).map(|t| t.title.clone());
            }
            self.active = i;
            self.items[i].focus_next = true;
        }
        if let Some(i) = close {
            self.items.remove(i);
            if self.items.is_empty() {
                self.open = false;
            }
        }
    }
}

/// Una sombra de 10 px que nace en `x` y se desvanece hacia la derecha, para separar dos zonas.
fn edge_shadow(painter: &egui::Painter, x: f32, y: egui::Rangef) {
    const WIDTH: f32 = 10.0;
    let (dark, clear) = (Color32::from_black_alpha(38), Color32::TRANSPARENT);
    let mut mesh = egui::Mesh::default();
    let corner = |pos: Pos2, color: Color32| egui::epaint::Vertex {
        pos,
        uv: egui::epaint::WHITE_UV,
        color,
    };
    mesh.vertices = vec![
        corner(pos2(x, y.min), dark),
        corner(pos2(x + WIDTH, y.min), clear),
        corner(pos2(x + WIDTH, y.max), clear),
        corner(pos2(x, y.max), dark),
    ];
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    painter.add(egui::Shape::mesh(mesh));
}

/// Icono de terminal: ventanita con «>_».
fn terminal_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.1, color);
    painter.rect_stroke(
        Rect::from_center_size(c, vec2(13.0, 11.0)),
        2.0,
        s,
        egui::StrokeKind::Inside,
    );
    painter.line_segment([c + vec2(-3.5, -2.0), c + vec2(-1.0, 0.0)], s);
    painter.line_segment([c + vec2(-1.0, 0.0), c + vec2(-3.5, 2.0)], s);
    painter.line_segment([c + vec2(0.5, 2.0), c + vec2(3.0, 2.0)], s);
}

#[cfg(test)]
#[path = "../../../../tests/widgets/editor/terminal/mod.rs"]
mod tests;
