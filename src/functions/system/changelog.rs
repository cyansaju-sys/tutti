//! Las novedades de cada versión: `CHANGELOG.md` y `CHANGELOG.en.md`, incluidos en la app.

use crate::functions::{system::prefs, system::storage};

const ES: &str = include_str!("../../../CHANGELOG.md");
const EN: &str = include_str!("../../../CHANGELOG.en.md");

/// La versión instalada.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Donde la app anterior apuntaba la última versión abierta.
const SEEN: &str = "last_seen_version";

/// Una sección `## Nombre (x.y.z)` o `## x.y.z`.
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub version: String,
    /// El nombre de la versión; vacío si no tiene.
    pub name: String,
    /// El Markdown de la sección.
    pub body: String,
}

/// La versión (entre paréntesis al final, o al principio) y el nombre de un título.
fn heading(head: &str) -> (&str, &str) {
    if let Some((name, version)) = head.strip_suffix(')').and_then(|h| h.rsplit_once('(')) {
        return (version.trim(), name);
    }
    head.split_once(' ').unwrap_or((head, ""))
}

/// Las secciones de un changelog, en el orden del archivo (la más nueva, primero).
pub fn parse(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let (version, name) = heading(head.trim());
            entries.push(Entry {
                version: version.trim_start_matches('v').to_owned(),
                name: name.trim().to_owned(),
                body: String::new(),
            });
        } else if let Some(entry) = entries.last_mut() {
            entry.body.push_str(line);
            entry.body.push('\n');
        }
    }
    entries
}

pub fn entries(english: bool) -> Vec<Entry> {
    parse(if english { EN } else { ES })
}

pub(crate) fn numbers(version: &str) -> [u32; 3] {
    let mut parts = version.split('.').map(|n| n.parse().unwrap_or(0));
    std::array::from_fn(|_| parts.next().unwrap_or(0))
}

/// Lo que hay que enseñar: lo posterior a `since` hasta `current` (lo que se saltó el usuario
/// también cuenta) o, sin `since`, lo de `current`. Si no sale nada, la sección más nueva.
pub fn shown(mut entries: Vec<Entry>, since: Option<&str>, current: &str) -> Vec<Entry> {
    let wanted = |e: &Entry| match since {
        Some(seen) => {
            numbers(&e.version) > numbers(seen) && numbers(&e.version) <= numbers(current)
        }
        None => e.version == current,
    };
    if entries.iter().any(wanted) {
        entries.retain(wanted);
    } else {
        entries.truncate(1);
    }
    entries
}

/// La versión de la que se viene, si se acaba de actualizar. La primera instalación no cuenta.
fn updated_from(seen: Option<String>, current: &str) -> Option<String> {
    seen.filter(|seen| seen != current)
}

/// Al arrancar: apunta la versión y dice desde cuál se actualizó, para enseñar las novedades.
pub fn startup() -> Option<String> {
    let seen = storage::setting(SEEN).and_then(|v| v.as_str().map(str::to_owned));
    if seen.as_deref() != Some(VERSION) {
        prefs::set(SEEN, VERSION);
    }
    updated_from(seen, VERSION)
}

#[cfg(test)]
#[path = "../../../tests/functions/system/changelog.rs"]
mod tests;
