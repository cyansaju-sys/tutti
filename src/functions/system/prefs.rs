//! Los ajustes del menú del engranaje, en el `settings.json` que compartimos con la app anterior.

use std::path::{Path, PathBuf};
use std::process::Command;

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

/// El «Modo agentes»: el chat junto al editor.
pub fn agent_mode() -> bool {
    storage::setting("editor_full")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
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
