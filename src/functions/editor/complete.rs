//! Autocompletado del editor, como en la app anterior: las palabras que ya hay en el archivo y,
//! en JSON, la palabra entre comillas junto a las claves que el archivo ya usa.

use std::collections::BTreeSet;
use std::ops::Range;

const MAX_OPTIONS: usize = 30;
/// Por encima de este tamaño no se recorre el archivo en cada pulsación.
const MAX_BYTES: usize = 512 * 1024;

/// Lo que se puede poner en lugar de la palabra que termina en el cursor.
#[derive(Debug, PartialEq)]
pub struct Completion {
    /// Los bytes de esa palabra.
    pub range: Range<usize>,
    pub options: Vec<String>,
}

fn is_word(c: char, json: bool) -> bool {
    c.is_alphanumeric() || c == '_' || (json && (c == '$' || c == '-'))
}

/// ¿El final de esta línea queda dentro de una cadena?
fn inside_string(line: &str) -> bool {
    let mut inside = false;
    let mut escaped = false;
    for c in line.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = inside,
            '"' => inside = !inside,
            _ => {}
        }
    }
    inside
}

/// Las claves (`"nombre":`) que el JSON ya usa.
fn json_keys(text: &str) -> impl Iterator<Item = &str> {
    text.lines().flat_map(|line| {
        let parts: Vec<&str> = line.split('"').collect();
        // Los trozos impares son el contenido de las cadenas.
        (1..parts.len().saturating_sub(1))
            .step_by(2)
            .filter(|&i| parts[i + 1].trim_start().starts_with(':'))
            .map(|i| parts[i])
            .filter(|key| !key.is_empty() && !key.contains('\\'))
            .collect::<Vec<_>>()
    })
}

/// `cursor` en bytes. `explicit` es que se pidió con Ctrl+Espacio: vale también sin nada escrito.
pub fn at(text: &str, cursor: usize, json: bool, explicit: bool) -> Option<Completion> {
    if text.len() > MAX_BYTES || !text.is_char_boundary(cursor) {
        return None;
    }
    let (before, after) = text.split_at(cursor);
    // En medio de una palabra no se ofrece nada solo.
    if !explicit && after.starts_with(|c| is_word(c, json)) {
        return None;
    }
    let start = before
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_word(c, json))
        .last()
        .map_or(cursor, |(i, _)| i);
    let typed = &text[start..cursor];
    if typed.is_empty() && !explicit {
        return None;
    }
    let lower = typed.to_lowercase();
    let fits = |word: &str| word != typed && word.to_lowercase().starts_with(&lower);

    let options = if json {
        let line = &before[..start];
        let line = line.rsplit('\n').next().unwrap_or_default();
        // Números y literales se quedan como están.
        let literal = matches!(typed, "true" | "false" | "null")
            || typed.starts_with(|c: char| c.is_ascii_digit() || c == '-');
        if inside_string(line) || literal {
            return None;
        }
        let keys: BTreeSet<&str> = json_keys(text).filter(|k| fits(k)).collect();
        let own = (!typed.is_empty()).then(|| format!("\"{typed}\""));
        own.into_iter()
            .chain(keys.into_iter().map(|k| format!("\"{k}\"")))
            .take(MAX_OPTIONS)
            .collect()
    } else {
        let mut words = BTreeSet::new();
        let mut from = None;
        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            if is_word(c, false) {
                from.get_or_insert(i);
            } else if let Some(from) = from.take() {
                let word = &text[from..i];
                // La que se está escribiendo no cuenta.
                if from != start
                    && word.len() > 1
                    && !word.starts_with(|c: char| c.is_ascii_digit())
                    && fits(word)
                {
                    words.insert(word);
                }
            }
        }
        let mut words: Vec<&str> = words.into_iter().collect();
        // Primero las que coinciden también en mayúsculas.
        words.sort_by_key(|w| !w.starts_with(typed));
        words
            .into_iter()
            .take(MAX_OPTIONS)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    (!options.is_empty()).then_some(Completion {
        range: start..cursor,
        options,
    })
}

#[cfg(test)]
#[path = "../../../tests/functions/editor/complete.rs"]
mod tests;
