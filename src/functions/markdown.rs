//! Lectura de Markdown sin dependencias, con lo mismo que entendía la app anterior: títulos, listas
//! y tareas, citas, código, tablas, énfasis, enlaces, la cabecera «--- clave: valor ---» y el HTML
//! habitual de los README (contenedores con `align`, títulos, énfasis, `<br>`, `<img>`, `<a href>`
//! y comentarios). Los enlaces, solo http(s).

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Inline {
    Text(String, Style),
    Image {
        /// Dirección web o ruta (relativa al archivo).
        src: String,
        alt: String,
        width: Option<f32>,
        link: Option<String>,
    },
    Break,
}

#[derive(Debug, PartialEq)]
pub struct Item {
    pub depth: usize,
    /// El número escrito, en las listas numeradas.
    pub number: Option<String>,
    /// Casilla «- [ ]» / «- [x]».
    pub done: Option<bool>,
    pub text: String,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, PartialEq)]
pub enum Block {
    Heading(usize, String),
    Paragraph(String),
    List(Vec<Item>),
    Quote(String),
    /// Lenguaje tras la valla (puede ir vacío) y código.
    Code(String, String),
    /// Lo que va dentro de un contenedor HTML centrado o a la derecha.
    Aligned(Align, Vec<Block>),
    Rule,
    Table {
        head: Vec<String>,
        align: Vec<Align>,
        rows: Vec<Vec<String>>,
    },
}

/// Separa la cabecera del archivo (como la de los steering de .tutti) del resto del texto.
pub fn front_matter(text: &str) -> (Vec<(String, String)>, &str) {
    let none = (Vec::new(), text);
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return none;
    };
    let mut meta = Vec::new();
    let mut used = 0;
    for line in rest.split_inclusive('\n') {
        used += line.len();
        if line.trim_end() == "---" {
            return (meta, &rest[used..]);
        }
        if let Some((key, value)) = line.trim().split_once(':')
            && !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            meta.push((key.to_owned(), value.trim().to_owned()));
        }
    }
    none // sin cierre no es una cabecera
}

pub fn blocks(source: &str) -> Vec<Block> {
    let source = without_comments(source);
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    fn flush(para: &mut Vec<&str>, out: &mut Vec<Block>) {
        if !para.is_empty() {
            out.push(Block::Paragraph(para.join(" ")));
            para.clear();
        }
    }
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            flush(&mut para, &mut out);
            let fence = &trimmed[..3];
            let language = trimmed[3..]
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_owned();
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with(fence) {
                code.push(lines[i]);
                i += 1;
            }
            out.push(Block::Code(language, code.join("\n")));
        } else if line.contains('|') && lines.get(i + 1).is_some_and(|l| is_separator(l)) {
            flush(&mut para, &mut out);
            let head = cells(line);
            let align = cells(lines[i + 1])
                .iter()
                .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
                    (true, true) => Align::Center,
                    (_, true) => Align::Right,
                    _ => Align::Left,
                })
                .collect();
            let mut rows = Vec::new();
            i += 2;
            while i < lines.len() && !lines[i].trim().is_empty() && lines[i].contains('|') {
                rows.push(cells(lines[i]));
                i += 1;
            }
            out.push(Block::Table { head, align, rows });
            continue;
        } else if let Some((name, align)) = container(trimmed)
            && let Some((inner, end)) = contents(&lines, i, name)
        {
            flush(&mut para, &mut out);
            let found = match name.strip_prefix('h').and_then(|n| n.parse().ok()) {
                Some(level) => vec![Block::Heading(level, inner.trim().replace('\n', " "))],
                // Sin la sangría del HTML, que en Markdown significaría otra cosa.
                None => blocks(&inner.lines().map(str::trim).collect::<Vec<_>>().join("\n")),
            };
            match align {
                Some(align) => out.push(Block::Aligned(align, found)),
                None => out.extend(found),
            }
            i = end;
        } else if trimmed.to_ascii_lowercase().starts_with("<hr") {
            flush(&mut para, &mut out);
            out.push(Block::Rule);
        } else if only_structure(trimmed) {
            flush(&mut para, &mut out);
        } else if let Some((level, text)) = heading(line) {
            flush(&mut para, &mut out);
            out.push(Block::Heading(level, text.to_owned()));
        } else if is_rule(trimmed) {
            flush(&mut para, &mut out);
            out.push(Block::Rule);
        } else if let Some(item) = list_item(line) {
            flush(&mut para, &mut out);
            match out.last_mut() {
                Some(Block::List(items)) => items.push(item),
                _ => out.push(Block::List(vec![item])),
            }
        } else if let Some(text) = line.strip_prefix('>') {
            flush(&mut para, &mut out);
            let text = text.strip_prefix(' ').unwrap_or(text);
            match out.last_mut() {
                Some(Block::Quote(q)) => {
                    q.push(' ');
                    q.push_str(text);
                }
                _ => out.push(Block::Quote(text.to_owned())),
            }
        } else if trimmed.is_empty() {
            flush(&mut para, &mut out);
        } else {
            para.push(trimmed);
        }
        i += 1;
    }
    flush(&mut para, &mut out);
    out
}

/// Quita los comentarios `<!-- -->`, salvo los que están dentro de un bloque de código.
fn without_comments(source: &str) -> String {
    let mut out = String::new();
    let (mut fenced, mut comment) = (false, false);
    for line in source.lines() {
        let start = line.trim_start();
        if !comment && (start.starts_with("```") || start.starts_with("~~~")) {
            fenced = !fenced;
        }
        if fenced {
            out.push_str(line);
        } else {
            let mut rest = line;
            let mut code = false;
            while let Some(c) = rest.chars().next() {
                if comment {
                    match rest.find("-->") {
                        Some(end) => {
                            rest = &rest[end + 3..];
                            comment = false;
                        }
                        None => break,
                    }
                } else if !code && rest.starts_with("<!--") {
                    rest = &rest[4..];
                    comment = true;
                } else {
                    code ^= c == '`';
                    out.push(c);
                    rest = &rest[c.len_utf8()..];
                }
            }
        }
        out.push('\n');
    }
    out
}

/// Nombre de la etiqueta con la que empieza `text` («<td …>», «</td>»), en minúsculas.
fn tag_name(text: &str) -> Option<String> {
    let rest = text.strip_prefix('<')?;
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    let after = rest[name.len()..].chars().next()?;
    (!name.is_empty() && matches!(after, ' ' | '>' | '/')).then(|| name.to_ascii_lowercase())
}

const CONTAINERS: [&str; 9] = ["div", "p", "center", "h1", "h2", "h3", "h4", "h5", "h6"];

/// Si la línea abre un contenedor, su etiqueta y la alineación que pide.
fn container(line: &str) -> Option<(&'static str, Option<Align>)> {
    if line.starts_with("</") {
        return None;
    }
    let name = tag_name(line)?;
    let name = CONTAINERS.into_iter().find(|c| *c == name)?;
    let tag = &line[..=line.find('>')?];
    let align = match attribute(tag, "align")
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("center") => Some(Align::Center),
        Some("right") => Some(Align::Right),
        _ => (name == "center").then_some(Align::Center),
    };
    Some((name, align))
}

/// Lo que hay dentro del contenedor abierto en la línea `from` y la línea donde se cierra.
fn contents(lines: &[&str], from: usize, name: &str) -> Option<(String, usize)> {
    let mut inner = String::new();
    let mut depth = 0;
    for (i, line) in lines.iter().enumerate().skip(from) {
        let mut rest = if i == from {
            let line = line.trim_start();
            &line[line.find('>')? + 1..]
        } else {
            line
        };
        while let Some(c) = rest.chars().next() {
            if tag_name(rest).is_some_and(|n| n == name) {
                if rest.starts_with("</") {
                    if depth == 0 {
                        return Some((inner, i));
                    }
                    depth -= 1;
                } else {
                    depth += 1;
                }
            }
            inner.push(c);
            rest = &rest[c.len_utf8()..];
        }
        inner.push('\n');
    }
    None // sin cierre
}

/// ¿La línea son solo etiquetas de estructura, sin nada que mostrar?
fn only_structure(line: &str) -> bool {
    const NAMES: [&str; 11] = [
        "div", "p", "center", "table", "thead", "tbody", "tr", "td", "th", "details", "summary",
    ];
    let mut rest = line;
    while !rest.is_empty() {
        let known = tag_name(rest).is_some_and(|n| NAMES.contains(&n.as_str()));
        match rest.find('>') {
            Some(end) if known => rest = rest[end + 1..].trim_start(),
            _ => return false,
        }
    }
    !line.is_empty()
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let line = line.trim_start_matches(' ');
    let level = line.len() - line.trim_start_matches('#').len();
    let rest = &line[level..];
    (indent <= 3 && (1..=6).contains(&level) && rest.starts_with(char::is_whitespace))
        .then(|| (level, rest.trim()))
}

fn is_rule(line: &str) -> bool {
    let marks: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3 && "-*_".contains(marks[0]) && marks.iter().all(|&c| c == marks[0])
}

fn list_item(line: &str) -> Option<Item> {
    let rest = line.trim_start();
    let indent = line[..line.len() - rest.len()].replace('\t', "  ").len();
    let (marker, text) = rest.split_once(char::is_whitespace)?;
    let number = marker
        .strip_suffix(['.', ')'])
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if number.is_none() && !matches!(marker, "-" | "*" | "+") {
        return None;
    }
    let mut text = text.trim_start();
    let mut done = None;
    for (mark, value) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
        if let Some(after) = text.strip_prefix(mark)
            && (after.is_empty() || after.starts_with(char::is_whitespace))
        {
            text = after.trim_start();
            done = Some(value);
            break;
        }
    }
    Some(Item {
        depth: (indent / 2).min(3),
        number: number.map(str::to_owned),
        done,
        text: text.to_owned(),
    })
}

/// La línea «|---|:--:|» bajo la cabecera de una tabla.
fn is_separator(line: &str) -> bool {
    line.contains('-') && line.trim().chars().all(|c| "|-: \t".contains(c))
}

/// Celdas de una fila «| a | b |»; respeta `\|` y los `|` dentro de código.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut code = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => cell.extend(chars.next()),
            '|' if !code => out.push(std::mem::take(&mut cell).trim().to_owned()),
            _ => {
                code ^= c == '`';
                cell.push(c);
            }
        }
    }
    out.push(cell.trim().to_owned());
    if line.starts_with('|') {
        out.remove(0);
    }
    if line.ends_with('|') && !line.ends_with("\\|") {
        out.pop();
    }
    out
}

/// Parte un texto en tramos con su estilo.
pub fn inline(text: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    spans(text, &Style::default(), &mut out);
    out
}

fn spans(text: &str, style: &Style, out: &mut Vec<Inline>) {
    let mut plain = String::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let before = text[..i].chars().next_back();
        let mut found = Vec::new();
        let used = token(rest, before, style, &mut found);
        if let Some(used) = used {
            if !plain.is_empty() {
                out.push(Inline::Text(std::mem::take(&mut plain), style.clone()));
            }
            out.append(&mut found);
            i += used;
        } else {
            let c = rest.chars().next().unwrap_or_default();
            plain.push(c);
            i += c.len_utf8();
        }
    }
    if !plain.is_empty() {
        out.push(Inline::Text(plain, style.clone()));
    }
}

/// Si `rest` empieza por una marca, añade lo que representa y devuelve cuántos bytes ocupa.
fn token(rest: &str, before: Option<char>, style: &Style, out: &mut Vec<Inline>) -> Option<usize> {
    if let Some(after) = rest.strip_prefix('`') {
        let end = after.find('`').filter(|&e| e > 0)?;
        let mut code = style.clone();
        code.code = true;
        out.push(Inline::Text(after[..end].to_owned(), code));
        return Some(end + 2);
    }
    for mark in ["**", "__", "~~", "*", "_"] {
        let Some(after) = rest.strip_prefix(mark) else {
            continue;
        };
        // Un «_» dentro de una palabra (nombre_de_variable) no es énfasis.
        let in_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if mark.starts_with('_') && in_word(before) {
            continue;
        }
        let Some(end) = after.find(mark).filter(|&e| e > 0) else {
            continue;
        };
        let inner = &after[..end];
        if inner.starts_with(char::is_whitespace)
            || inner.ends_with(char::is_whitespace)
            || (mark.starts_with('_') && in_word(after[end + mark.len()..].chars().next()))
        {
            continue;
        }
        let mut next = style.clone();
        match mark {
            "**" | "__" => next.bold = true,
            "~~" => next.strike = true,
            _ => next.italic = true,
        }
        spans(inner, &next, out);
        return Some(end + 2 * mark.len());
    }
    if let Some(after) = rest.strip_prefix("![") {
        let (alt, tail) = after.split_once("](")?;
        let (target, _) = tail.split_once(')')?;
        // «ruta "título"»: el título no se usa.
        let src = target.split(" \"").next()?.trim();
        let src = src.trim_start_matches('<').trim_end_matches('>');
        if src.is_empty() || alt.contains(']') {
            return None;
        }
        out.push(Inline::Image {
            src: src.to_owned(),
            alt: alt.to_owned(),
            width: None,
            link: style.link.clone(),
        });
        return Some(alt.len() + target.len() + 5);
    }
    if let Some(after) = rest.strip_prefix('[') {
        // La etiqueta puede llevar corchetes dentro (una insignia: «[![a](img)](url)»).
        let mut depth = 0;
        let close = after.char_indices().find_map(|(i, c)| match c {
            '[' => {
                depth += 1;
                None
            }
            ']' if depth == 0 => Some(i),
            ']' => {
                depth -= 1;
                None
            }
            _ => None,
        })?;
        let label = &after[..close];
        let (url, _) = after[close + 1..].strip_prefix('(')?.split_once(')')?;
        if label.is_empty() || !is_web(url) {
            return None;
        }
        link(label, url, style, out);
        return Some(label.len() + url.len() + 4);
    }
    if rest.starts_with('<') {
        let end = rest.find('>')?;
        let tag = &rest[..=end];
        let lower = tag.to_ascii_lowercase();
        if matches!(lower.as_str(), "<br>" | "<br/>" | "<br />") {
            out.push(Inline::Break);
            return Some(tag.len());
        }
        let name = tag_name(rest)?;
        if name == "img" {
            let alt = attribute(tag, "alt").unwrap_or("imagen");
            match attribute(tag, "src").filter(|src| !src.is_empty()) {
                Some(src) => out.push(Inline::Image {
                    src: src.to_owned(),
                    alt: alt.to_owned(),
                    width: attribute(tag, "width").and_then(|w| w.parse().ok()),
                    link: style.link.clone(),
                }),
                None => out.push(Inline::Text(format!("[{alt}]"), style.clone())),
            }
            return Some(tag.len());
        }
        let mut next = style.clone();
        match name.as_str() {
            "b" | "strong" => next.bold = true,
            "i" | "em" => next.italic = true,
            "s" | "del" | "strike" => next.strike = true,
            "code" | "kbd" => next.code = true,
            "a" => {
                next.link = attribute(tag, "href")
                    .filter(|u| is_web(u))
                    .map(str::to_owned)
            }
            // Sin estilo propio aquí: solo se quita la etiqueta.
            "sub" | "sup" | "u" | "small" | "span" | "font" | "div" | "p" | "center"
            | "summary" | "details" | "table" | "tr" | "td" | "th" => return Some(tag.len()),
            _ => return None, // «<config>» y similares son texto
        }
        if tag.starts_with("</") {
            return Some(tag.len()); // cierre suelto
        }
        let close = format!("</{name}>");
        return match rest.to_ascii_lowercase().find(&close) {
            Some(at) => {
                spans(&rest[end + 1..at], &next, out);
                Some(at + close.len())
            }
            None => Some(tag.len()),
        };
    }
    None
}

fn link(label: &str, url: &str, style: &Style, out: &mut Vec<Inline>) {
    let mut next = style.clone();
    next.link = Some(url.to_owned());
    spans(label, &next, out);
}

fn is_web(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://"))
        && !url.contains(char::is_whitespace)
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.to_ascii_lowercase().find(&format!(" {name}="))? + name.len() + 2;
    let value = &tag[start..];
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    value[1..].split(quote).next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str, style: Style) -> Inline {
        Inline::Text(t.into(), style)
    }

    #[test]
    fn front_matter_is_split_from_body() {
        let (meta, body) = front_matter("---\ninclusion: auto\nname: api\n---\n# Hola\n");
        assert_eq!(meta[1], ("name".into(), "api".into()));
        assert_eq!(body, "# Hola\n");
        assert_eq!(front_matter("---\nsin cierre").1, "---\nsin cierre");
    }

    #[test]
    fn lists_tasks_and_code() {
        let found = blocks("## T\n- [x] a\n  - b\n1. c\n\n```rs\n# no es título\n```\n");
        assert_eq!(found[0], Block::Heading(2, "T".into()));
        let Block::List(items) = &found[1] else {
            panic!("lista");
        };
        assert_eq!((items[0].done, items[1].depth), (Some(true), 1));
        assert_eq!(items[2].number.as_deref(), Some("1"));
        assert_eq!(found[2], Block::Code("rs".into(), "# no es título".into()));
    }

    #[test]
    fn tables_keep_pipes_inside_code() {
        let found = blocks("| a | b |\n|:--|--:|\n| `x|y` | 2 |");
        let Block::Table { head, align, rows } = &found[0] else {
            panic!("tabla");
        };
        assert_eq!(head, &["a", "b"]);
        assert_eq!(align, &[Align::Left, Align::Right]);
        assert_eq!(rows[0], ["`x|y`", "2"]);
    }

    #[test]
    fn inline_styles_and_links() {
        let bold = Style {
            bold: true,
            ..Style::default()
        };
        assert_eq!(
            inline("a **b** snake_case_x"),
            [
                text("a ", Style::default()),
                text("b", bold),
                text(" snake_case_x", Style::default())
            ]
        );
        let link = Style {
            link: Some("https://a.dev".into()),
            ..Style::default()
        };
        assert_eq!(inline("[ver](https://a.dev)"), [text("ver", link)]);
        assert_eq!(
            inline("[x](javascript:1)"),
            [text("[x](javascript:1)", Style::default())]
        );
        assert_eq!(inline("ñ * é <br>")[1], Inline::Break);
    }

    #[test]
    fn images_local_html_and_badges() {
        let image = |src: &str, width, link: Option<&str>| Inline::Image {
            src: src.into(),
            alt: "a".into(),
            width,
            link: link.map(str::to_owned),
        };
        assert_eq!(
            inline("![a](./docs/x.png \"t\")"),
            [image("./docs/x.png", None, None)]
        );
        assert_eq!(
            inline("<img src=\"x.png\" width=\"120\" alt=\"a\" />"),
            [image("x.png", Some(120.0), None)]
        );
        assert_eq!(
            inline("[![a](https://i.dev/b.svg)](https://a.dev)"),
            [image("https://i.dev/b.svg", None, Some("https://a.dev"))]
        );
    }

    #[test]
    fn html_tags_and_comments() {
        let found = blocks(
            "<div align=\"center\">\n  <h2>Hola</h2>\n  <sub>nota</sub>\n</div>\n<!-- fuera\n -->\n<table>\n<tr>\n",
        );
        assert_eq!(
            found,
            [Block::Aligned(
                Align::Center,
                vec![
                    Block::Heading(2, "Hola".into()),
                    Block::Paragraph("<sub>nota</sub>".into())
                ]
            )]
        );
        let bold = Style {
            bold: true,
            ..Style::default()
        };
        assert_eq!(
            inline("<sub><b>a</b></sub> <config>"),
            [text("a", bold), text(" <config>", Style::default())]
        );
        assert_eq!(
            blocks("`<!-- a -->`"),
            [Block::Paragraph("`<!-- a -->`".into())]
        );
    }
}
