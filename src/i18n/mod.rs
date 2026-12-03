//! Textos de la interfaz: `locales/es.json` y `locales/en.json`, con las mismas claves que en la
//! app anterior. `{nombre}` se sustituye con `tv`.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::functions::{prefs, storage};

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
mod tests {
    use super::*;

    #[test]
    fn both_languages_have_the_same_keys() {
        let (es, en) = (texts(false), texts(true));
        assert!(!es.is_empty());
        let missing: Vec<_> = es.keys().filter(|k| !en.contains_key(*k)).collect();
        assert!(missing.is_empty(), "sin traducir: {missing:?}");
        assert_eq!(es.len(), en.len());
    }

    /// Una clave mal escrita dejaría un hueco en la pantalla.
    #[test]
    fn every_key_used_in_the_code_exists() {
        fn scan(dir: &std::path::Path, missing: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    scan(&path, missing);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.ends_with("i18n/mod.rs")
                {
                    let code = std::fs::read_to_string(&path).unwrap();
                    for call in ["t(\"", "tv(\""] {
                        for (at, _) in code.match_indices(call) {
                            let before = code[..at].chars().next_back();
                            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                                continue;
                            }
                            let key = code[at + call.len()..].split('"').next().unwrap();
                            if !texts(false).contains_key(key) {
                                missing.push(format!("{}: {key}", path.display()));
                            }
                        }
                    }
                }
            }
        }
        let mut missing = Vec::new();
        scan(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut missing,
        );
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn automatic_follows_the_system() {
        assert!(!is_english(Pref::Auto, "es_PE.UTF-8"));
        assert!(is_english(Pref::Auto, "en_US.UTF-8"));
        assert!(is_english(Pref::Auto, "fr_FR"));
        assert!(!is_english(Pref::Es, "en_US"));
    }
}
