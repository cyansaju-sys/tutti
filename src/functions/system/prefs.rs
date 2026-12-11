//! Los ajustes del menú del engranaje, en el `settings.json` que compartimos con la app anterior.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::RwLock;

use serde_json::Value;

use crate::functions::{mcp, system::storage};

/// La fuente que proponía la app anterior (solo se carga si el usuario la guarda).
pub const DEFAULT_EDITOR_FONT: &str = "'Droid Sans Mono', monospace";

fn text(key: &str) -> Option<String> {
    storage::setting(key)?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

pub fn set(key: &str, value: impl Into<Value>) {
    storage::set_setting(key, value.into());
}

pub fn theme() -> Option<String> {
    text("theme")
}

/// Si el color de acento sigue al del sistema.
pub fn system_accent() -> bool {
    storage::setting("system_accent")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn sidebar_right() -> bool {
    text("sidebar_side").as_deref() == Some("right")
}

pub fn md_preview() -> bool {
    storage::setting("editor_md_preview")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Si el chat propone el siguiente mensaje al acabar cada respuesta.
pub fn chat_suggestions() -> bool {
    storage::setting("chat_suggestions")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Las sugerencias de GitHub Copilot: apagadas mientras no se pidan, porque envían código fuera.
pub fn copilot_enabled() -> bool {
    storage::setting("copilot_enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Cuándo se guardan solos los archivos con cambios.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AutoSave {
    Off,
    AfterDelay,
    OnFocusChange,
}

impl AutoSave {
    pub fn id(self) -> &'static str {
        match self {
            AutoSave::Off => "off",
            AutoSave::AfterDelay => "afterDelay",
            AutoSave::OnFocusChange => "onFocusChange",
        }
    }

    pub fn parse(id: &str) -> Self {
        match id {
            "afterDelay" => AutoSave::AfterDelay,
            "onFocusChange" => AutoSave::OnFocusChange,
            _ => AutoSave::Off,
        }
    }
}

/// Lo que cambia el editor al dibujarse: se lee en cada fotograma, así que se guarda en memoria.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EditorPrefs {
    pub font_size: f32,
    pub line_numbers: bool,
    pub word_wrap: bool,
    pub auto_save: AutoSave,
    pub format_on_save: bool,
}

/// El tamaño de letra con el que parte el editor y los límites que se admiten.
pub const FONT_SIZE: f32 = 12.5;
pub const FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 8.0..=32.0;

static EDITOR: RwLock<Option<EditorPrefs>> = RwLock::new(None);

fn flag(key: &str, default: bool) -> bool {
    storage::setting(key)
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

fn load_editor() -> EditorPrefs {
    EditorPrefs {
        font_size: storage::setting("editor_font_size")
            .and_then(|v| v.as_f64())
            .map_or(FONT_SIZE, |v| v as f32)
            .clamp(*FONT_SIZE_RANGE.start(), *FONT_SIZE_RANGE.end()),
        line_numbers: flag("editor_line_numbers", true),
        word_wrap: flag("editor_word_wrap", false),
        auto_save: AutoSave::parse(&text("editor_auto_save").unwrap_or_default()),
        format_on_save: flag("editor_format_on_save", false),
    }
}

/// Los ajustes del editor (leídos del disco la primera vez).
pub fn editor_prefs() -> EditorPrefs {
    if let Ok(cache) = EDITOR.read()
        && let Some(prefs) = *cache
    {
        return prefs;
    }
    let prefs = load_editor();
    if let Ok(mut cache) = EDITOR.write() {
        *cache = Some(prefs);
    }
    prefs
}

/// Cambia los ajustes del editor y guarda solo los que se movieron.
pub fn set_editor_prefs(new: EditorPrefs) {
    let old = editor_prefs();
    if let Ok(mut cache) = EDITOR.write() {
        *cache = Some(new);
    }
    if new.font_size != old.font_size {
        set("editor_font_size", f64::from(new.font_size));
    }
    if new.line_numbers != old.line_numbers {
        set("editor_line_numbers", new.line_numbers);
    }
    if new.word_wrap != old.word_wrap {
        set("editor_word_wrap", new.word_wrap);
    }
    if new.auto_save != old.auto_save {
        set("editor_auto_save", new.auto_save.id());
    }
    if new.format_on_save != old.format_on_save {
        set("editor_format_on_save", new.format_on_save);
    }
}

/// La pizarra compartida entre agentes (`.tutti/notes.md` y sus herramientas MCP).
pub fn agent_notes() -> bool {
    flag("agent_notes", false)
}

pub fn editor_font() -> Option<String> {
    text("editor_font")
}

pub fn icon_flavor() -> Option<String> {
    text("icon_flavor")
}

pub fn custom_shell() -> String {
    text("default_shell").unwrap_or_default()
}

/// La ruta de un ejecutable: tal cual si lleva carpetas; si es un nombre, se busca en el PATH.
pub fn resolve_executable(name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if name.contains(std::path::MAIN_SEPARATOR) {
        return is_executable(Path::new(name)).then(|| PathBuf::from(name));
    }
    // En Windows las CLI son `.exe` o, instaladas con npm, `.cmd`.
    let endings: &[&str] = if cfg!(windows) && Path::new(name).extension().is_none() {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&mcp::extended_path())
        .flat_map(|dir| {
            endings
                .iter()
                .map(move |end| dir.join(format!("{name}{end}")))
        })
        .find(|p| is_executable(p))
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    meta.is_file()
}

/// El shell de las terminales nuevas: el elegido (si sigue existiendo) o el del sistema.
pub fn shell() -> String {
    if let Some(path) = resolve_executable(&custom_shell()) {
        return path.to_string_lossy().into_owned();
    }
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "cmd.exe".into()
            } else {
                "/bin/sh".into()
            }
        })
}

/// El archivo de la primera fuente instalada de una lista como la de CSS («'Fira Code', monospace»).
/// Usa fontconfig (`fc-match`), así que solo encuentra algo donde exista.
pub fn font_file(families: &str) -> Option<PathBuf> {
    for wanted in families.split(',') {
        let wanted = wanted.trim().trim_matches(['\'', '"']);
        if wanted.is_empty() || wanted.eq_ignore_ascii_case("monospace") {
            continue;
        }
        let output = Command::new("fc-match")
            .args(["-f", "%{family}\n%{file}", "--", wanted])
            .output()
            .ok()?;
        let output = String::from_utf8_lossy(&output.stdout).into_owned();
        // `fc-match` siempre contesta algo: solo vale si es la familia pedida.
        if let Some((family, file)) = output.split_once('\n')
            && family
                .split(',')
                .any(|f| f.trim().eq_ignore_ascii_case(wanted))
        {
            return Some(PathBuf::from(file));
        }
    }
    None
}

#[cfg(test)]
#[path = "../../../tests/functions/system/prefs.rs"]
mod tests;
