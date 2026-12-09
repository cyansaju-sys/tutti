//! Vista previa de Markdown: dibuja lo que lee `functions::editor::markdown`.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Galley, Id, Margin, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::functions::editor::highlight::Highlighter;
use crate::functions::editor::markdown::{self, Block, Inline, Item};
use crate::i18n::t;
use crate::ui::code;
use crate::ui::theme::{ACCENT, BG, LINE, MUTED, TEXT, overlay};

// Medidas de la vista de la app anterior (text-[12.5px] leading-relaxed, gap-2, max-w-5xl).
const SIZE: f32 = 12.5;
const LEADING: f32 = 1.625;
const MAX_WIDTH: f32 = 1024.0;

/// El documento entero, con su cabecera si la tiene, en el espacio disponible.
pub fn show(ui: &mut Ui, source: &str, folder: &Path) {
    // Las rutas de las imágenes son relativas a la carpeta del archivo.
    ui.data_mut(|d| d.insert_temp(folder_id(), folder.to_path_buf()));
    let (meta, body) = markdown::front_matter(source);
    ScrollArea::vertical()
        .id_salt("markdown-preview")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            Frame::NONE
                .inner_margin(Margin::symmetric(16, 20))
                .show(ui, |ui| {
                    // Columna centrada.
                    let width = ui.available_width().min(MAX_WIDTH);
                    let side = (ui.available_width() - width) / 2.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            document(ui, &meta, body);
                        });
                    });
                });
        });
}

/// El Markdown dentro de otra cosa (un mensaje del chat): sin desplazamiento ni márgenes propios.
pub fn inline(ui: &mut Ui, source: &str, folder: &Path) {
    ui.data_mut(|d| d.insert_temp(folder_id(), folder.to_path_buf()));
    ui.scope(|ui| document(ui, &[], source));
}

fn folder_id() -> Id {
    Id::unique("markdown-folder")
}

/// La imagen que pide el documento; `None` si el origen no es la web ni un archivo.
fn picture<'a>(ui: &Ui, src: &str, alt: &str, width: Option<f32>) -> Option<egui::Image<'a>> {
    let uri = if src.starts_with("http://") || src.starts_with("https://") {
        src.to_owned()
    } else if src.contains("://") || src.starts_with("data:") {
        return None;
    } else {
        let folder: std::path::PathBuf = ui.data(|d| d.get_temp(folder_id()))?;
        let path = folder.join(src.replace("%20", " "));
        format!("file://{}", path.display())
    };
    let max = width.unwrap_or(f32::INFINITY).min(ui.available_width());
    Some(
        egui::Image::new(uri)
            .alt_text(alt)
            .fit_to_original_size(1.0)
            .max_width(max),
    )
}

fn document(ui: &mut Ui, meta: &[(String, String)], body: &str) {
    // Lo que se lee sí se puede seleccionar y copiar.
    ui.style_mut().interaction.selectable_labels = true;
    ui.spacing_mut().item_spacing.y = 8.0;
    if !meta.is_empty() {
        header(ui, meta);
        ui.add_space(8.0);
    }
    if body.trim().is_empty() {
        ui.label(
            RichText::new(t("tutti.empty"))
                .size(12.0)
                .color(MUTED.get()),
        );
    }
    for (i, block) in markdown::blocks(body).iter().enumerate() {
        ui.push_id(i, |ui| draw(ui, block, markdown::Align::Left));
    }
}

/// Cuánto del hueco libre va a la izquierda.
fn factor(align: markdown::Align) -> f32 {
    match align {
        markdown::Align::Left => 0.0,
        markdown::Align::Center => 0.5,
        markdown::Align::Right => 1.0,
    }
}

fn boxed(fill: u8, padding: Margin) -> Frame {
    Frame::NONE
        .fill(overlay(fill))
        .corner_radius(6.0)
        .inner_margin(padding)
}

/// La cabecera «--- clave: valor ---» como una rejilla de dos columnas.
fn header(ui: &mut Ui, meta: &[(String, String)]) {
    boxed(10, Margin::symmetric(12, 10))
        .stroke(Stroke::new(1.0, LINE.get()))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let key_font = FontId::monospace(10.5);
            let keys: Vec<Arc<Galley>> = meta
                .iter()
                .map(|(k, _)| {
                    ui.painter()
                        .layout_no_wrap(k.to_uppercase(), key_font.clone(), ACCENT.get())
                })
                .collect();
            let column = keys.iter().map(|g| g.size().x).fold(0.0, f32::max);
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            for ((_, value), key) in meta.iter().zip(keys) {
                ui.horizontal_top(|ui| {
                    let (slot, _) = ui.allocate_exact_size(vec2(column, 18.0), Sense::hover());
                    ui.painter().galley(
                        pos2(slot.left(), slot.center().y - key.size().y / 2.0),
                        key,
                        ACCENT.get(),
                    );
                    ui.add_space(16.0);
                    let text = RichText::new(value)
                        .size(11.5)
                        .line_height(Some(18.0))
                        .color(TEXT.get().gamma_multiply(0.85));
                    ui.add(egui::Label::new(text).wrap());
                });
            }
        });
}

/// Texto con estilos que salta de línea; los enlaces se abren en el navegador.
fn rich(ui: &mut Ui, text: &str, color: Color32) {
    flow(ui, &markdown::inline(text), color, 0.0);
}

/// Como `rich`, pero con cada línea centrada o a la derecha.
fn aligned(ui: &mut Ui, text: &str, color: Color32, align: markdown::Align) {
    if align == markdown::Align::Left {
        return rich(ui, text, color);
    }
    let parts = markdown::inline(text);
    for line in parts.split(|p| *p == Inline::Break) {
        let width: f32 = line
            .iter()
            .map(|part| match part {
                Inline::Text(text, style) => {
                    let font = if style.code {
                        FontId::monospace(SIZE * 0.9)
                    } else {
                        FontId::proportional(SIZE)
                    };
                    ui.painter()
                        .layout_no_wrap(text.clone(), font, color)
                        .size()
                        .x
                }
                Inline::Image {
                    src, alt, width, ..
                } => picture(ui, src, alt, *width)
                    .and_then(|i| {
                        i.load_and_calc_size(ui, vec2(ui.available_width(), f32::INFINITY))
                    })
                    .map_or(0.0, |size| size.x),
                Inline::Break => 0.0,
            })
            .sum();
        // Si no cabe en una línea, queda alineado a la izquierda.
        let space = (ui.available_width() - width - 1.0).max(0.0) * factor(align);
        flow(ui, line, color, space);
    }
}

fn flow(ui: &mut Ui, parts: &[Inline], color: Color32, indent: f32) {
    let full = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.spacing_mut().interact_size.y = SIZE * LEADING;
        ui.add_space(indent);
        for part in parts {
            let (text, style) = match part {
                Inline::Text(text, style) => (text, style),
                Inline::Break => {
                    ui.end_row();
                    continue;
                }
                Inline::Image {
                    src,
                    alt,
                    width,
                    link,
                } => {
                    let max = width.unwrap_or(full).min(full);
                    match picture(ui, src, alt, *width) {
                        Some(image) => {
                            let image = image.max_width(max);
                            let response = ui.add(image.sense(Sense::click()));
                            if let Some(url) = link
                                && response.on_hover_text(url).clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                        }
                        None => {
                            ui.label(RichText::new(format!("[{alt}]")).color(MUTED.get()));
                        }
                    }
                    continue;
                }
            };
            // La negrita se distingue por el brillo: la fuente no trae ese peso.
            let mut t = RichText::new(text)
                .size(SIZE)
                .line_height(Some(SIZE * LEADING))
                .color(if style.bold { TEXT.get() } else { color });
            if style.italic {
                t = t.italics();
            }
            if style.strike {
                t = t.strikethrough();
            }
            if style.code {
                t = t
                    .monospace()
                    .size(SIZE * 0.9)
                    .color(ACCENT.get())
                    .background_color(overlay(20));
            }
            match &style.link {
                Some(url) => {
                    ui.hyperlink_to(t.color(ACCENT.get()).underline(), url)
                        .on_hover_text(url);
                }
                None => {
                    ui.label(t);
                }
            }
        }
    });
}

/// Los tramos en un solo texto maquetable (títulos y celdas), con el primer enlace que haya.
fn job(text: &str, size: f32, color: Color32) -> (LayoutJob, Option<String>) {
    let mut job = LayoutJob::default();
    let mut link = None;
    for part in markdown::inline(text) {
        let (text, style) = match part {
            Inline::Text(text, style) => (text, style),
            Inline::Image { alt, .. } => (format!("[{alt}]"), Default::default()),
            Inline::Break => {
                job.append("\n", 0.0, TextFormat::default());
                continue;
            }
        };
        let font = if style.code {
            FontId::monospace(size * 0.9)
        } else {
            FontId::proportional(size)
        };
        let accent = style.code || style.link.is_some();
        let mut format = TextFormat::simple(font, if accent { ACCENT.get() } else { color });
        format.italics = style.italic;
        if style.code {
            format.background = overlay(20);
        }
        if style.strike {
            format.strikethrough = Stroke::new(1.0, color);
        }
        job.append(&text, 0.0, format);
        link = link.or(style.link);
    }
    (job, link)
}

/// Pinta dos veces con medio píxel de desfase: hace de seminegrita.
fn semibold(painter: &egui::Painter, pos: egui::Pos2, galley: Arc<Galley>) {
    painter.galley(pos, galley.clone(), TEXT.get());
    painter.galley(pos + vec2(0.4, 0.0), galley, TEXT.get());
}

fn heading(ui: &mut Ui, level: usize, text: &str, align: markdown::Align) {
    let (size, top, color) = match level {
        1 => (17.0, 4.0, TEXT.get()),
        2 => (14.0, 16.0, TEXT.get()),
        3 => (13.0, 12.0, TEXT.get()),
        _ => (12.0, 12.0, MUTED.get()),
    };
    ui.add_space(top);
    let (mut job, link) = job(text, size, color);
    job.wrap.max_width = ui.available_width();
    let galley = ui.painter().layout_job(job);
    let free = (ui.available_width() - galley.size().x).max(0.0) * factor(align);
    let (slot, response) = ui.allocate_exact_size(galley.size() + vec2(free, 0.0), Sense::click());
    let rect = Rect::from_min_size(slot.min + vec2(free, 0.0), galley.size());
    semibold(ui.painter(), rect.min, galley);
    if let Some(url) = link
        && response.on_hover_text(&url).clicked()
    {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
}

fn draw(ui: &mut Ui, block: &Block, align: markdown::Align) {
    let body = TEXT.get().gamma_multiply(0.9);
    match block {
        Block::Heading(level, text) => heading(ui, *level, text, align),
        Block::Paragraph(text) => aligned(ui, text, body, align),
        Block::Aligned(align, blocks) => {
            for (i, block) in blocks.iter().enumerate() {
                ui.push_id(i, |ui| draw(ui, block, *align));
            }
        }
        Block::Quote(text) => {
            let inner = Frame::NONE
                .inner_margin(Margin {
                    left: 14,
                    ..Margin::ZERO
                })
                .show(ui, |ui| rich(ui, text, MUTED.get()));
            let r = inner.response.rect;
            ui.painter().vline(
                r.left() + 1.0,
                r.y_range(),
                Stroke::new(2.0, ACCENT.get().gamma_multiply(0.5)),
            );
        }
        Block::Code(language, code) => code_block(ui, language, code),
        Block::Rule => {
            ui.add_space(4.0);
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().hline(
                line.x_range(),
                line.center().y,
                Stroke::new(1.0, LINE.get()),
            );
            ui.add_space(4.0);
        }
        Block::List(items) => {
            ui.spacing_mut().item_spacing.y = 0.0;
            for it in items {
                list_item(ui, it, body);
            }
        }
        Block::Table { head, align, rows } => {
            ScrollArea::horizontal()
                .id_salt("table")
                .show(ui, |ui| table(ui, head, align, rows));
        }
    }
}

/// Tabla con bordes compartidos, cabecera sombreada y celdas de una sola línea.
fn table(ui: &mut Ui, head: &[String], align: &[markdown::Align], rows: &[Vec<String>]) {
    const PAD: egui::Vec2 = vec2(6.0, 8.0);
    let columns = head.len();
    if columns == 0 {
        return;
    }
    let lines: Vec<Vec<(Arc<Galley>, Option<String>)>> = std::iter::once(head)
        .chain(rows.iter().map(Vec::as_slice))
        .enumerate()
        .map(|(r, cells)| {
            let color = if r == 0 {
                TEXT.get()
            } else {
                TEXT.get().gamma_multiply(0.9)
            };
            (0..columns)
                .map(|c| {
                    let text = cells.get(c).map_or("", String::as_str);
                    let (mut job, link) = job(text, 12.0, color);
                    job.wrap.max_width = f32::INFINITY;
                    (ui.painter().layout_job(job), link)
                })
                .collect()
        })
        .collect();
    let widths: Vec<f32> = (0..columns)
        .map(|c| lines.iter().map(|l| l[c].0.size().x).fold(0.0, f32::max) + PAD.x * 2.0)
        .collect();
    let heights: Vec<f32> = lines
        .iter()
        .map(|l| l.iter().map(|(g, _)| g.size().y).fold(0.0, f32::max) + PAD.y * 2.0)
        .collect();

    let size = vec2(widths.iter().sum(), heights.iter().sum());
    let (rect, _) = ui.allocate_exact_size(size + vec2(1.0, 1.0), Sense::hover());
    let rect = Rect::from_min_size(rect.min, size);
    let painter = ui.painter().clone();
    painter.rect_filled(
        Rect::from_min_size(rect.min, vec2(size.x, heights[0])),
        0.0,
        overlay(15),
    );
    let line = Stroke::new(1.0, LINE.get());
    let mut y = rect.top();
    for (r, cells) in lines.into_iter().enumerate() {
        let mut x = rect.left();
        for (c, (galley, link)) in cells.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(x, y), vec2(widths[c], heights[r]));
            x += widths[c];
            painter.rect_stroke(
                Rect::from_min_max(cell.min, cell.max + vec2(1.0, 1.0)),
                0.0,
                line,
                StrokeKind::Inside,
            );
            let free = cell.width() - PAD.x * 2.0 - galley.size().x;
            let shift = match align.get(c) {
                Some(markdown::Align::Center) => free / 2.0,
                Some(markdown::Align::Right) => free,
                _ => 0.0,
            };
            let pos = cell.min + PAD + vec2(shift, 0.0);
            if r == 0 {
                semibold(&painter, pos, galley);
            } else {
                painter.galley(pos, galley, TEXT.get());
            }
            // Una celda con enlace es pulsable entera.
            if let Some(url) = link
                && ui
                    .interact(cell, ui.scope_id().with((r, c)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(&url)
                    .clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
        y += heights[r];
    }
}

fn list_item(ui: &mut Ui, it: &Item, color: Color32) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(it.depth as f32 * 16.0);
        // Las tareas no tienen sangría de viñeta: la casilla ocupa su sitio.
        let width = if it.done.is_some() { 22.0 } else { 20.0 };
        let (mark, _) = ui.allocate_exact_size(vec2(width, SIZE * LEADING), Sense::hover());
        let p = ui.painter();
        match (it.done, &it.number) {
            (Some(done), _) => {
                let square =
                    Rect::from_min_size(pos2(mark.left(), mark.top() + 3.0), vec2(14.0, 14.0));
                if done {
                    p.rect_filled(square, 3.0, ACCENT.get());
                    let c = square.center();
                    let s = Stroke::new(1.5, BG.get());
                    p.line_segment([c + vec2(-3.0, 0.0), c + vec2(-1.0, 2.5)], s);
                    p.line_segment([c + vec2(-1.0, 2.5), c + vec2(3.5, -2.5)], s);
                } else {
                    p.rect_stroke(
                        square,
                        3.0,
                        Stroke::new(1.0, LINE.get()),
                        StrokeKind::Inside,
                    );
                }
            }
            (None, Some(number)) => {
                p.text(
                    pos2(mark.right() - 6.0, mark.center().y),
                    Align2::RIGHT_CENTER,
                    format!("{number}."),
                    FontId::proportional(SIZE),
                    ACCENT.get(),
                );
            }
            (None, None) => {
                p.circle_filled(
                    pos2(mark.right() - 11.0, mark.center().y),
                    2.5,
                    ACCENT.get(),
                );
            }
        }
        ui.vertical(|ui| match it.done {
            Some(true) => rich(ui, &format!("~~{}~~", it.text), MUTED.get()),
            _ => rich(ui, &it.text, color),
        });
    });
}

/// Bloque de código; el botón de copiar aparece al pasar el ratón.
fn code_block(ui: &mut Ui, language: &str, code: &str) {
    let block = boxed(15, Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ScrollArea::horizontal().id_salt("code").show(ui, |ui| {
            // Colorear cuesta: se guarda mientras el bloque no cambie.
            let id = Id::unique(("markdown-code", language, code));
            let cached: Option<Arc<LayoutJob>> = ui.data(|d| d.get_temp(id));
            let text = cached.unwrap_or_else(|| {
                let mut highlighter = Highlighter::for_language(language);
                let mut job = code::job(highlighter.as_mut(), code, FontId::monospace(11.5));
                for section in &mut job.sections {
                    section.format.line_height = Some(11.5 * 1.375);
                }
                let job = Arc::new(job);
                ui.data_mut(|d| d.insert_temp(id, job.clone()));
                job
            });
            ui.add(egui::Label::new((*text).clone()).extend());
        });
    });
    let rect = block.response.rect;
    if !ui.rect_contains_pointer(rect) {
        return;
    }
    let button = Rect::from_min_size(
        pos2(rect.right() - 28.0, rect.top() + 6.0),
        vec2(22.0, 22.0),
    );
    let id: Id = ui.scope_id().with("copy");
    let response = ui.interact(button, id, Sense::click());
    let now = ui.input(|i| i.time);
    if response.clicked() {
        ui.ctx().copy_text(code.to_owned());
        ui.data_mut(|d| d.insert_temp(id, now));
    }
    // Durante un momento se ve la marca de «copiado».
    let copied = ui
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|at| now - at < 1.5);
    let color = if response.hovered() {
        TEXT.get()
    } else {
        MUTED.get()
    };
    let s = Stroke::new(1.2, color);
    let p = ui.painter();
    p.rect_filled(button, 4.0, BG.get());
    let c = button.center();
    if copied {
        p.line_segment([c + vec2(-4.5, 0.0), c + vec2(-1.5, 3.5)], s);
        p.line_segment([c + vec2(-1.5, 3.5), c + vec2(5.0, -3.5)], s);
    } else {
        for offset in [vec2(-1.5, -1.5), vec2(1.5, 1.5)] {
            p.rect_stroke(
                Rect::from_center_size(c + offset, vec2(8.0, 9.0)),
                1.5,
                s,
                StrokeKind::Middle,
            );
        }
    }
    response.on_hover_text(if copied { t("md.copied") } else { t("md.copy") });
}
