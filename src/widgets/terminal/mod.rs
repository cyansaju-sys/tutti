use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align2, Color32, Event, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, Sense,
    Stroke, Ui, UiBuilder, pos2, vec2,
};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::ui::theme::{ACCENT, ACCENT_BG, DANGER, MUTED, TERMINAL, TERMINAL_BAR, TEXT, overlay};

const FONT_SIZE: f32 = 12.0;
/// Fondo del texto seleccionado.
const SELECTION: Color32 = Color32::from_rgb(0x2b, 0x3a, 0x52);
const SCROLLBACK: usize = 5000;
const HEADER_HEIGHT: f32 = 38.0;
const LIST_WIDTH: f32 = 150.0;
const ROW_HEIGHT: f32 = 26.0;

/// Una sesión de shell: un pty, un emulador de terminal (vt100) y un hilo que lee la salida.
pub struct Terminal {
    parser: Arc<Mutex<vt100::Parser>>,
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    exited: Arc<AtomicBool>,
    size: (u16, u16),
    focus_next: bool,
    title: String,
    /// Nombre del shell (zsh, bash…), para las pestañas.
    pub shell: String,
    /// Selección con el ratón: (ancla, extremo) en coordenadas de la pantalla visible (fila, columna).
    selection: Option<((u16, u16), (u16, u16))>,
}

impl Terminal {
    pub fn spawn(ctx: &egui::Context, cwd: &Path, title: String) -> Result<Self, String> {
        let size = PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = native_pty_system()
            .openpty(size)
            .map_err(|e| e.to_string())?;

        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "cmd.exe".into()
                } else {
                    "/bin/sh".into()
                }
            });
        let shell_name = Path::new(&shell)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| shell.clone());
        let mut cmd = CommandBuilder::new(shell);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        let parser = Arc::new(Mutex::new(vt100::Parser::new(
            NonZeroU16::new(24).unwrap(),
            NonZeroU16::new(80).unwrap(),
            SCROLLBACK,
        )));
        let exited = Arc::new(AtomicBool::new(false));
        {
            let (parser, exited, ctx) = (parser.clone(), exited.clone(), ctx.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    if let Ok(mut p) = parser.lock() {
                        p.process(&buf[..n]);
                    }
                    ctx.request_repaint();
                }
                exited.store(true, Ordering::Relaxed);
                ctx.request_repaint();
            });
        }

        Ok(Self {
            parser,
            writer,
            master: pair.master,
            child,
            exited,
            size: (24, 80),
            focus_next: true,
            title,
            shell: shell_name,
            selection: None,
        })
    }

    pub fn exited(&self) -> bool {
        self.exited.load(Ordering::Relaxed)
    }

    fn send(&mut self, bytes: &[u8]) {
        let _ = self.writer.write_all(bytes);
        let _ = self.writer.flush();
        self.selection = None;
        if let Ok(mut p) = self.parser.lock() {
            p.screen_mut().set_scrollback(0); // al escribir, se vuelve al final
        }
    }

    /// Texto de la selección (sin espacios sobrantes al final de cada línea).
    fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection?;
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        let guard = self.parser.lock().ok()?;
        let screen = guard.screen();
        let (_, cols) = self.size;
        let mut lines = Vec::new();
        for row in start.0..=end.0 {
            let from = if row == start.0 { start.1 } else { 0 };
            let to = if row == end.0 {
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
        let text = lines.join("\n");
        (!text.trim().is_empty()).then_some(text)
    }

    fn select_all(&mut self) {
        let (rows, cols) = self.size;
        self.selection = Some(((0, 0), (rows.saturating_sub(1), cols.saturating_sub(1))));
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
        if let Ok(mut p) = self.parser.lock() {
            p.set_size(r, c);
        }
    }

    /// Dibuja la terminal en todo el espacio disponible y le pasa el teclado si tiene el foco.
    pub fn ui(&mut self, ui: &mut Ui) {
        let font = FontId::monospace(FONT_SIZE);
        let probe = ui.painter().layout_no_wrap("M".into(), font.clone(), TEXT);
        let (cell_w, cell_h) = (probe.size().x, probe.size().y.ceil());

        // Se reserva todo el espacio: así el panel recuerda la altura a la que se estira.
        let (outer, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        // Márgenes como en la app anterior: px-2, pt-1.5, pb-3.
        let area = Rect::from_min_max(outer.min + vec2(8.0, 6.0), outer.max - vec2(8.0, 12.0));
        let cols = (area.width() / cell_w).floor().max(2.0) as u16;
        let rows = (area.height() / cell_h).floor().max(1.0) as u16;
        self.resize(rows, cols);

        // Sin el borde superior ni el inferior: ahí está el tirador que ajusta la altura del panel.
        let response = ui.interact(
            outer.shrink2(vec2(0.0, 5.0)),
            Id::unique(("term", self.title.as_str())),
            Sense::click_and_drag(),
        );
        if response.clicked() || response.drag_started() || self.focus_next {
            response.request_focus();
            self.focus_next = false;
        }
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
                self.selection = Some((cell_at(p), cell_at(p)));
            } else if response.dragged_by(egui::PointerButton::Primary) {
                if let Some((anchor, _)) = self.selection {
                    self.selection = Some((anchor, cell_at(p)));
                }
            } else if response.clicked_by(egui::PointerButton::Primary) {
                self.selection = None;
            }
        }
        // Menú del botón derecho: copiar, pegar y seleccionar todo (como la app anterior).
        let has_selection = self.selected_text().is_some();
        response.context_menu(|ui| {
            ui.set_width(170.0);
            if has_selection && crate::widgets::menu::item(ui, "Copiar", None, true).clicked() {
                if let Some(text) = self.selected_text() {
                    ui.ctx().copy_text(text);
                }
                self.selection = None;
            }
            if crate::widgets::menu::item(ui, "Pegar", None, true).clicked() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                self.focus_next = true;
            }
            crate::widgets::menu::separator(ui);
            if crate::widgets::menu::item(ui, "Seleccionar todo", None, true).clicked() {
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
        if response.hovered() {
            self.handle_scroll(ui, cell_h);
        }

        let Ok(mut guard) = self.parser.lock() else {
            return;
        };
        let screen = guard.screen_mut();
        let scrolled = screen.scrollback() > 0;
        let (cur_row, cur_col) = screen.cursor_position();
        let show_cursor = !screen.hide_cursor() && !scrolled;
        let painter = ui.painter_at(outer);
        let selection = self.selection;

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
                if bg != TERMINAL {
                    painter.rect_filled(rect, 0.0, bg);
                }
                if !run.trim().is_empty() {
                    painter.text(rect.min, Align2::LEFT_TOP, run.as_str(), font.clone(), fg);
                }
                if underline {
                    painter.hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0, fg));
                }
                run.clear();
            };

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
                    fg = Color32::WHITE;
                }
                if cell.dim() {
                    fg = fg.gamma_multiply(0.6);
                }
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if let Some((a, b)) = selection {
                    let (start, end) = if a <= b { (a, b) } else { (b, a) };
                    if (row, col) >= start && (row, col) <= end {
                        bg = SELECTION;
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
                let blink = ui.input(|i| (i.time / 0.53) as u64 % 2 == 0);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(265));
                if blink {
                    let bar = Rect::from_min_size(origin + vec2(0.0, 1.0), vec2(2.0, cell_h - 2.0));
                    painter.rect_filled(bar, 0.0, ACCENT);
                }
            } else {
                let r = Rect::from_min_size(origin, vec2(cell_w, cell_h));
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, MUTED), egui::StrokeKind::Inside);
            }
        }
        if scrolled {
            painter.text(
                outer.right_top() + vec2(-12.0, 8.0),
                Align2::RIGHT_TOP,
                "↑ historial",
                FontId::proportional(11.0),
                MUTED,
            );
        }
    }

    fn handle_scroll(&mut self, ui: &Ui, cell_h: f32) {
        let delta = ui.input(|i| i.smooth_scroll_delta.y);
        if delta == 0.0 {
            return;
        }
        if let Ok(mut p) = self.parser.lock() {
            let screen = p.screen_mut();
            if screen.alternate_screen() {
                return;
            }
            self.selection = None;
            let lines = (delta / cell_h).round() as i64;
            let now = screen.scrollback() as i64;
            screen.set_scrollback((now + lines).max(0) as usize);
        }
    }

    fn handle_input(&mut self, ui: &Ui) {
        let events = ui.input(|i| i.events.clone());
        let (app_cursor, bracketed) = self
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
        let _ = self.child.kill();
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
        if let Some(letter) = key.name().chars().next().filter(|_| key.name().len() == 1) {
            if letter.is_ascii_alphabetic() {
                return Some(vec![letter.to_ascii_uppercase() as u8 - b'A' + 1]);
            }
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
                TEXT
            } else {
                TERMINAL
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
    match i {
        0..=15 => {
            let (r, g, b) = ANSI[i as usize];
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

/// Panel inferior con varias terminales en pestañas.
#[derive(Default)]
pub struct Terminals {
    items: Vec<Terminal>,
    active: usize,
    counter: usize,
    pub open: bool,
    /// Panel maximizado (ocupa todo el alto de la zona de trabajo).
    pub maximized: bool,
    error: Option<String>,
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
            }
            Err(e) => {
                self.error = Some(format!("No se pudo abrir la terminal: {e}"));
                self.open = true;
            }
        }
    }

    /// Muestra u oculta el panel; las sesiones siguen vivas mientras está oculto.
    pub fn toggle(&mut self, ctx: &egui::Context, cwd: &Path) {
        if self.open {
            self.open = false;
        } else if self.items.is_empty() {
            self.add(ctx, cwd);
        } else {
            self.open = true;
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, cwd: &Path) {
        // Las sesiones cuyo shell terminó se cierran solas; si fue con error, se avisa.
        let mut i = 0;
        while i < self.items.len() {
            if self.items[i].exited() {
                let mut t = self.items.remove(i);
                if let Ok(status) = t.child.wait() {
                    if !status.success() {
                        self.error = Some(format!(
                            "«{}» terminó con código {}",
                            t.shell,
                            status.exit_code()
                        ));
                    }
                }
            } else {
                i += 1;
            }
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
        if self.items.is_empty() && self.error.is_none() {
            self.open = false;
            return;
        }

        let (full, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_HEIGHT));
        let body = Rect::from_min_max(pos2(full.left(), header.bottom()), full.max);

        ui.painter().rect_filled(
            header,
            egui::CornerRadius {
                nw: 7,
                ne: 7,
                sw: 0,
                se: 0,
            },
            TERMINAL_BAR,
        );
        self.header(ui, header, cwd);

        // Con más de una terminal aparece la lista a la derecha, como en VS Code.
        let list_width = if self.items.len() > 1 {
            LIST_WIDTH
        } else {
            0.0
        };
        let term_rect =
            Rect::from_min_max(body.min, pos2(body.right() - list_width, body.bottom()));
        if list_width > 0.0 {
            let list = Rect::from_min_max(pos2(term_rect.right(), body.top()), body.max);
            self.list(ui, list);
        }

        if let Some(error) = &self.error {
            ui.painter().text(
                term_rect.left_top() + vec2(14.0, 10.0),
                Align2::LEFT_TOP,
                error,
                FontId::proportional(12.0),
                DANGER,
            );
        }
        if let Some(t) = self.items.get_mut(self.active) {
            ui.scope_builder(UiBuilder::new().max_rect(term_rect), |ui| t.ui(ui));
        }
    }

    /// Cabecera: «Problemas | Terminal» a la izquierda; shell activo, «+» y cerrar a la derecha.
    fn header(&mut self, ui: &mut Ui, rect: Rect, cwd: &Path) {
        // Borde inferior de la cabecera (dentro de ella: el fondo de la terminal, que va debajo, no lo tapa).
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, overlay(36)),
        );

        // Selector de pestañas del panel (solo «Terminal» tiene contenido por ahora).
        let font = FontId::proportional(12.0);
        let measure = |ui: &Ui, text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font.clone(), TEXT)
                .size()
                .x
        };
        let (w_problems, w_terminal) = (
            measure(ui, "Problemas") + 24.0,
            measure(ui, "Terminal") + 24.0,
        );
        let group = Rect::from_min_size(
            pos2(rect.left() + 10.0, rect.center().y - 13.0),
            vec2(w_problems + w_terminal + 4.0, 26.0),
        );
        ui.painter().rect_stroke(
            group,
            6.0,
            Stroke::new(1.0, overlay(30)),
            egui::StrokeKind::Inside,
        );
        let problems = Rect::from_min_size(group.min + vec2(2.0, 2.0), vec2(w_problems, 22.0));
        let terminal = Rect::from_min_size(
            problems.right_top() + vec2(0.0, 0.0),
            vec2(w_terminal, 22.0),
        );
        ui.painter().rect_filled(terminal, 4.0, ACCENT_BG);
        ui.painter().text(
            problems.center(),
            Align2::CENTER_CENTER,
            "Problemas",
            font.clone(),
            MUTED,
        );
        ui.painter().text(
            terminal.center(),
            Align2::CENTER_CENTER,
            "Terminal",
            font.clone(),
            TEXT,
        );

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
                    TEXT
                } else {
                    MUTED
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
            &|p, c, col| {
                let s = Stroke::new(1.2, col);
                if maximized {
                    p.rect_stroke(
                        Rect::from_center_size(c + vec2(1.0, -1.0), vec2(7.0, 7.0)),
                        1.0,
                        s,
                        egui::StrokeKind::Inside,
                    );
                    p.rect_stroke(
                        Rect::from_center_size(c + vec2(-1.5, 1.5), vec2(7.0, 7.0)),
                        1.0,
                        s,
                        egui::StrokeKind::Inside,
                    );
                } else {
                    p.rect_stroke(
                        Rect::from_center_size(c, vec2(9.0, 9.0)),
                        1.0,
                        s,
                        egui::StrokeKind::Inside,
                    );
                }
            },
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
        if let Some(t) = self.items.get(self.active) {
            let label = ui.painter().layout_no_wrap(t.shell.clone(), font, TEXT);
            let right = x.get() - 2.0;
            let left = right - label.size().x;
            ui.painter().galley(
                pos2(left, rect.center().y - label.size().y / 2.0),
                label,
                TEXT,
            );
            terminal_icon(ui.painter(), pos2(left - 14.0, rect.center().y), MUTED);
        }
    }

    /// Lista vertical de terminales (icono + nombre del shell), con «×» al pasar el ratón.
    fn list(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter()
            .vline(rect.left(), rect.y_range(), Stroke::new(1.0, overlay(20)));
        let mut select = None;
        let mut close = None;
        for (i, t) in self.items.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(rect.left() + 1.0, rect.top() + 4.0 + i as f32 * ROW_HEIGHT),
                vec2(rect.width() - 1.0, ROW_HEIGHT),
            );
            let response = ui.interact(row, Id::unique(("term-row", i)), Sense::click());
            if i == self.active {
                ui.painter().rect_filled(row, 0.0, ACCENT_BG);
            } else if response.hovered() {
                ui.painter().rect_filled(row, 0.0, overlay(15));
            }
            terminal_icon(ui.painter(), pos2(row.left() + 16.0, row.center().y), MUTED);
            ui.painter().text(
                pos2(row.left() + 30.0, row.center().y),
                Align2::LEFT_CENTER,
                &t.shell,
                FontId::proportional(12.0),
                if i == self.active { TEXT } else { MUTED },
            );
            let x_rect =
                Rect::from_center_size(pos2(row.right() - 14.0, row.center().y), vec2(16.0, 16.0));
            let x_response = ui.interact(x_rect, Id::unique(("term-row-close", i)), Sense::click());
            if response.hovered() {
                let s = Stroke::new(1.2, if x_response.hovered() { DANGER } else { MUTED });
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
