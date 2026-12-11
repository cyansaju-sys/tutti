//! Edición por líneas y por pares de signos, como el teclado de la app anterior: sangrar, mover,
//! copiar y borrar líneas, comentar, abrir línea, cerrar paréntesis y comillas, y el par de un signo.
//! Todo trabaja con bytes sobre el texto y devuelve el cambio, sin tocar nada.

use std::ops::Range;

/// Un cambio: sustituye `range` por `insert` y deja `select` (en bytes del texto ya cambiado).
#[derive(Debug, PartialEq)]
pub struct Edit {
    pub range: Range<usize>,
    pub insert: String,
    pub select: Range<usize>,
}

/// Las líneas completas que toca la selección, sin el salto final. Una selección que acaba justo al
/// principio de una línea no la incluye.
fn block(text: &str, sel: &Range<usize>) -> Range<usize> {
    let start = text[..sel.start].rfind('\n').map_or(0, |i| i + 1);
    let mut to = sel.end;
    if sel.end > sel.start && text[..sel.end].ends_with('\n') {
        to -= 1;
    }
    let end = text[to..].find('\n').map_or(text.len(), |i| to + i);
    start..end.max(start)
}

/// Una sustitución dentro del bloque: en `at` (absoluto) se quitan `remove` bytes y se pone `insert`.
struct Change {
    at: usize,
    remove: usize,
    insert: String,
}

/// Rehace el bloque con los cambios (en orden) y lleva la selección con ellos.
fn rebuild(text: &str, b: Range<usize>, sel: &Range<usize>, changes: &[Change]) -> Option<Edit> {
    if changes.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut at = b.start;
    for c in changes {
        out.push_str(&text[at..c.at]);
        out.push_str(&c.insert);
        at = c.at + c.remove;
    }
    out.push_str(&text[at..b.end]);
    let map = |p: usize| {
        let mut p2 = p as isize;
        for c in changes.iter().filter(|c| p >= c.at) {
            p2 += c.insert.len() as isize - c.remove.min(p - c.at) as isize;
        }
        p2 as usize
    };
    Some(Edit {
        range: b,
        insert: out,
        select: map(sel.start)..map(sel.end),
    })
}

fn leading(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// Las líneas del bloque con su byte de inicio.
fn lines_of<'a>(text: &'a str, b: &Range<usize>) -> Vec<(usize, &'a str)> {
    let mut at = b.start;
    text[b.clone()]
        .split('\n')
        .map(|line| {
            let start = at;
            at += line.len() + 1;
            (start, line)
        })
        .collect()
}

/// Sangra (o quita un nivel de sangría) en todas las líneas tocadas; las vacías no se sangran.
pub fn indent(text: &str, sel: &Range<usize>, unit: &str, more: bool) -> Option<Edit> {
    let b = block(text, sel);
    let changes: Vec<Change> = lines_of(text, &b)
        .into_iter()
        .filter_map(|(at, line)| {
            if more {
                (!line.is_empty()).then(|| Change {
                    at,
                    remove: 0,
                    insert: unit.to_owned(),
                })
            } else {
                let remove = if line.starts_with(unit) {
                    unit.len()
                } else if line.starts_with('\t') {
                    1
                } else {
                    line.bytes()
                        .take(unit.len())
                        .take_while(|&c| c == b' ')
                        .count()
                };
                (remove > 0).then(|| Change {
                    at,
                    remove,
                    insert: String::new(),
                })
            }
        })
        .collect();
    rebuild(text, b, sel, &changes)
}

/// Sube o baja las líneas tocadas, cambiándolas de sitio con la de al lado.
pub fn move_lines(text: &str, sel: &Range<usize>, up: bool) -> Option<Edit> {
    let b = block(text, sel);
    if up {
        if b.start == 0 {
            return None;
        }
        let prev_end = b.start - 1;
        let prev_start = text[..prev_end].rfind('\n').map_or(0, |i| i + 1);
        let shift = prev_end - prev_start + 1;
        Some(Edit {
            range: prev_start..b.end,
            insert: format!("{}\n{}", &text[b.clone()], &text[prev_start..prev_end]),
            select: sel.start - shift..sel.end - shift,
        })
    } else {
        if b.end >= text.len() {
            return None;
        }
        let next_start = b.end + 1;
        let next_end = text[next_start..]
            .find('\n')
            .map_or(text.len(), |i| next_start + i);
        let shift = next_end - next_start + 1;
        Some(Edit {
            range: b.start..next_end,
            insert: format!("{}\n{}", &text[next_start..next_end], &text[b.clone()]),
            select: sel.start + shift..sel.end + shift,
        })
    }
}

/// Duplica las líneas tocadas, debajo (la selección pasa a la copia) o encima.
pub fn copy_lines(text: &str, sel: &Range<usize>, up: bool) -> Option<Edit> {
    let b = block(text, sel);
    let lines = &text[b.clone()];
    if up {
        Some(Edit {
            range: b.start..b.start,
            insert: format!("{lines}\n"),
            select: sel.clone(),
        })
    } else {
        let shift = lines.len() + 1;
        Some(Edit {
            range: b.end..b.end,
            insert: format!("\n{lines}"),
            select: sel.start + shift..sel.end + shift,
        })
    }
}

/// Borra las líneas tocadas, con su salto.
pub fn delete_lines(text: &str, sel: &Range<usize>) -> Option<Edit> {
    let b = block(text, sel);
    let range = if b.end < text.len() {
        b.start..b.end + 1
    } else if b.start > 0 {
        b.start - 1..b.end
    } else {
        b.clone()
    };
    if range.is_empty() {
        return None;
    }
    let at = range.start;
    Some(Edit {
        range,
        insert: String::new(),
        select: at..at,
    })
}

/// Abre una línea vacía debajo o encima, con la sangría de la actual.
pub fn open_line(text: &str, sel: &Range<usize>, below: bool) -> Edit {
    let b = block(text, sel);
    if below {
        let start = text[..b.end].rfind('\n').map_or(0, |i| i + 1);
        let indent = &text[start..start + leading(&text[start..b.end])];
        let insert = format!("\n{indent}");
        let cursor = b.end + insert.len();
        Edit {
            range: b.end..b.end,
            insert,
            select: cursor..cursor,
        }
    } else {
        let line = &text[b.start
            ..text[b.start..]
                .find('\n')
                .map_or(text.len(), |i| b.start + i)];
        let indent = &line[..leading(line)];
        let cursor = b.start + indent.len();
        Edit {
            range: b.start..b.start,
            insert: format!("{indent}\n"),
            select: cursor..cursor,
        }
    }
}

/// El signo de comentario de línea del lenguaje, si lo tiene.
pub fn comment_prefix(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "rs" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "c" | "h" | "cc" | "cpp" | "hpp"
        | "cs" | "java" | "go" | "swift" | "kt" | "dart" | "php" | "scss" | "less" | "jsonc" => {
            "//"
        }
        "py" | "sh" | "bash" | "zsh" | "yml" | "yaml" | "toml" | "rb" | "conf" | "ini"
        | "dockerfile" | "r" | "pl" | "ex" | "exs" => "#",
        "lua" | "sql" | "hs" => "--",
        _ => return None,
    })
}

/// Comenta las líneas tocadas, o las descomenta si ya lo estaban todas.
pub fn toggle_comment(text: &str, sel: &Range<usize>, prefix: &str) -> Option<Edit> {
    let b = block(text, sel);
    let lines: Vec<_> = lines_of(text, &b)
        .into_iter()
        .filter(|(_, l)| !l.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let all = lines
        .iter()
        .all(|(_, l)| l[leading(l)..].starts_with(prefix));
    let changes: Vec<Change> = if all {
        lines
            .iter()
            .map(|(at, l)| {
                let from = leading(l);
                let space = usize::from(l[from + prefix.len()..].starts_with(' '));
                Change {
                    at: at + from,
                    remove: prefix.len() + space,
                    insert: String::new(),
                }
            })
            .collect()
    } else {
        let column = lines.iter().map(|(_, l)| leading(l)).min().unwrap_or(0);
        lines
            .iter()
            .map(|(at, _)| Change {
                at: at + column,
                remove: 0,
                insert: format!("{prefix} "),
            })
            .collect()
    };
    rebuild(text, b, sel, &changes)
}

const CLOSERS: &str = ")]}:;>";

fn closer(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' | '\'' | '`' => open,
        _ => return None,
    })
}

/// El efecto de teclear `typed`: cierra el par, salta un cierre que ya está o envuelve lo
/// seleccionado. `None` si el campo debe escribirlo tal cual.
pub fn type_pair(text: &str, sel: &Range<usize>, typed: char) -> Option<Edit> {
    let close = closer(typed);
    if sel.start != sel.end {
        let close = close?;
        let inner = &text[sel.clone()];
        return Some(Edit {
            range: sel.clone(),
            insert: format!("{typed}{inner}{close}"),
            select: sel.start + 1..sel.start + 1 + inner.len(),
        });
    }
    let at = sel.start;
    let next = text[at..].chars().next();
    let quote = matches!(typed, '"' | '\'' | '`');
    if (quote || matches!(typed, ')' | ']' | '}')) && next == Some(typed) {
        return Some(Edit {
            range: at..at,
            insert: String::new(),
            select: at + 1..at + 1,
        });
    }
    let close = close?;
    let prev = text[..at].chars().next_back();
    if quote && prev.is_some_and(|c| c.is_alphanumeric() || c == '\\' || c == typed) {
        return None;
    }
    if next.is_some_and(|c| !c.is_whitespace() && !CLOSERS.contains(c)) {
        return None;
    }
    Some(Edit {
        range: at..at,
        insert: format!("{typed}{close}"),
        select: at + 1..at + 1,
    })
}

/// Retroceso entre un par vacío («()», «""»): borra los dos.
pub fn backspace_pair(text: &str, sel: &Range<usize>) -> Option<Edit> {
    if sel.start != sel.end || sel.start == 0 {
        return None;
    }
    let at = sel.start;
    let prev = text[..at].chars().next_back()?;
    let next = text[at..].chars().next()?;
    (closer(prev) == Some(next)).then(|| Edit {
        range: at - prev.len_utf8()..at + next.len_utf8(),
        insert: String::new(),
        select: at - prev.len_utf8()..at - prev.len_utf8(),
    })
}

/// A cuánto se mira hacia los lados buscando el par de un signo.
const REACH: usize = 20_000;

/// El signo junto al cursor (`at`, en bytes) y su pareja, si la tiene.
pub fn matching_bracket(text: &str, at: usize) -> Option<(usize, usize)> {
    let before = text[..at]
        .chars()
        .next_back()
        .map(|c| (at - c.len_utf8(), c));
    let after = text[at..].chars().next().map(|c| (at, c));
    [after, before].into_iter().flatten().find_map(|(pos, c)| {
        let found = match c {
            '(' | '[' | '{' => scan_forward(text, pos, c, closer(c)?),
            ')' => scan_back(text, pos, '(', c),
            ']' => scan_back(text, pos, '[', c),
            '}' => scan_back(text, pos, '{', c),
            _ => None,
        }?;
        Some((pos, found))
    })
}

fn scan_forward(text: &str, pos: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    let end = (pos + REACH).min(text.len());
    let end = (end..=text.len()).find(|&i| text.is_char_boundary(i))?;
    for (i, c) in text[pos..end].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(pos + i);
            }
        }
    }
    None
}

fn scan_back(text: &str, pos: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    let start = pos.saturating_sub(REACH);
    let start = (0..=start).rev().find(|&i| text.is_char_boundary(i))?;
    for (i, c) in text[start..=pos].char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            depth -= 1;
            if depth == 0 {
                return Some(start + i);
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "../../../tests/functions/editor/lines.rs"]
mod tests;
