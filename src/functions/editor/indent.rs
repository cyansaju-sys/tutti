//! La sangría al pulsar Enter, como en la app anterior: la línea nueva sigue la de la actual y gana
//! un nivel tras abrir un bloque.

use std::ops::Range;

#[derive(Debug, PartialEq)]
pub struct Newline {
    /// Los bytes que se sustituyen.
    pub range: Range<usize>,
    pub insert: String,
    /// El byte en el que queda el cursor, ya con el cambio hecho.
    pub cursor: usize,
}

/// El salto de línea que sustituye a `selection` (en bytes). `unit` es un nivel de sangría y
/// `colon`, si los dos puntos abren bloque (Python, YAML).
pub fn newline(text: &str, selection: Range<usize>, unit: &str, colon: bool) -> Newline {
    let start = text[..selection.start].rfind('\n').map_or(0, |i| i + 1);
    let before = &text[start..selection.start];
    let indent = &before[..before.len() - before.trim_start_matches([' ', '\t']).len()];
    let open = before.trim_end().chars().next_back();
    let close = match open {
        Some('{') => Some('}'),
        Some('[') => Some(']'),
        Some('(') => Some(')'),
        _ => None,
    };
    let deeper = close.is_some() || (colon && open == Some(':'));
    // Los espacios que quedaban tras el cursor no se suman a la sangría.
    let rest = text[selection.end..].trim_start_matches([' ', '\t']);
    let end = text.len() - rest.len();

    let mut insert = format!("\n{indent}");
    if deeper {
        insert.push_str(unit);
    }
    let cursor = selection.start + insert.len();
    // Entre un par vacío, el cierre baja a su propia línea.
    if close.is_some() && rest.chars().next() == close {
        insert.push('\n');
        insert.push_str(indent);
    }
    Newline {
        range: selection.start..end,
        insert,
        cursor,
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/editor/indent.rs"]
mod tests;
