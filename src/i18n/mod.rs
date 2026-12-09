//! Textos de la interfaz: `locales/es.json` y `locales/en.json`, con las mismas claves que en la
//! app anterior. `{nombre}` se sustituye con `tv`.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::functions::{system::prefs, system::storage};

const ES: &str = include_str!("locales/es.json");
const EN: &str = include_str!("locales/en.json");

/// El idioma en que se pinta. Sin `init` (en las pruebas), español.
static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Lo que elige el usuario.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pref {
    /// El del sistema.
    Auto,
    Es,
    En,
}

impl Pref {
    fn id(self) -> &'static str {
        match self {
            Pref::Auto => "auto",
            Pref::Es => "es",
            Pref::En => "en",
        }
    }
}

type Texts = HashMap<String, String>;

fn texts(english: bool) -> &'static Texts {
    static CELLS: [OnceLock<Texts>; 2] = [OnceLock::new(), OnceLock::new()];
    CELLS[usize::from(english)]
        .get_or_init(|| serde_json::from_str(if english { EN } else { ES }).unwrap_or_default())
}

/// Si se está pintando en inglés.
pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// El texto de una clave en el idioma en uso.
pub fn t(key: &str) -> &'static str {
    texts(ENGLISH.load(Ordering::Relaxed))
        .get(key)
        .map_or("", String::as_str)
}

/// Como `t`, rellenando los huecos `{nombre}`.
pub fn tv(key: &str, vars: &[(&str, &str)]) -> String {
    vars.iter().fold(t(key).to_owned(), |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    })
}

/// El texto de una clave en todos los idiomas: para reconocer lo que Tutti escribió con otro.
pub fn in_every_language(key: &str) -> [&'static str; 2] {
    [false, true].map(|english| texts(english).get(key).map_or("", String::as_str))
}

/// «auto» sigue al sistema: español si su idioma empieza por «es», inglés en cualquier otro caso.
fn is_english(pref: Pref, locale: &str) -> bool {
    match pref {
        Pref::Es => false,
        Pref::En => true,
        Pref::Auto => !locale.to_lowercase().starts_with("es"),
    }
}

fn system_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        // Sin ninguna (Windows), español, como la app anterior.
        .unwrap_or_else(|| "es".into())
}

pub fn pref() -> Pref {
    match storage::setting("language")
        .as_ref()
        .and_then(|v| v.as_str())
    {
        Some("es") => Pref::Es,
        Some("en") => Pref::En,
        _ => Pref::Auto,
    }
}

fn apply(pref: Pref) {
    ENGLISH.store(is_english(pref, &system_locale()), Ordering::Relaxed);
}

/// Al arrancar: pone el idioma guardado.
pub fn init() {
    apply(pref());
}

pub fn set_pref(pref: Pref) {
    prefs::set("language", pref.id());
    apply(pref);
}

#[cfg(test)]
#[path = "../../tests/i18n/mod.rs"]
mod tests;
