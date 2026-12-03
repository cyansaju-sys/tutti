//! Hooks al estilo de Kiro: archivos JSON en `.tutti/hooks/`:
//! `{ "version": "v1", "hooks": [{ "name", "description", "trigger", "matcher", "action", "timeout", "enabled" }] }`.
//! Aquí se leen, se encienden o apagan y se autoriza el proyecto.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::functions::storage;

pub const TRIGGERS: [&str; 4] = ["PostFileSave", "PreToolUse", "PostToolUse", "Stop"];
/// El único evento que Tutti puede ejecutar; los demás son de la sesión interna de cada agente.
const SUPPORTED: &str = "PostFileSave";

#[derive(Clone, Default)]
pub struct Hook {
    pub file: PathBuf,
    /// Posición dentro de su archivo.
    pub index: usize,
    pub name: String,
    pub description: String,
    pub trigger: String,
    pub matcher: String,
    /// `command`, `agent` o vacío.
    pub action: String,
    pub enabled: bool,
    pub supported: bool,
    pub error: Option<String>,
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

/// Lee un archivo de hooks. Si no es válido, una sola entrada con el error (así se ve qué falla).
pub fn parse(file: &Path, content: &str) -> Vec<Hook> {
    let bad = |error: &str| {
        vec![Hook {
            file: file.to_path_buf(),
            name: file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            error: Some(error.to_owned()),
            ..Hook::default()
        }]
    };
    let Ok(data) = serde_json::from_str::<Value>(content) else {
        return bad("No es un JSON válido");
    };
    let (true, Some(hooks)) = (data["version"] == "v1", data["hooks"].as_array()) else {
        return bad("Falta «version»: «v1» y la lista «hooks»");
    };
    hooks
        .iter()
        .enumerate()
        .map(|(index, h)| {
            let name = text(h, "name");
            let name = if name.trim().is_empty() {
                format!("#{}", index + 1)
            } else {
                name.trim().to_owned()
            };
            let action = match h["action"]["type"].as_str() {
                Some(t @ ("command" | "agent")) => t.to_owned(),
                _ => String::new(),
            };
            let trigger = text(h, "trigger");
            let error = if !TRIGGERS.contains(&trigger.as_str()) {
                let shown = if trigger.is_empty() { "—" } else { &trigger };
                Some(format!("Evento desconocido: {shown}"))
            } else if action.is_empty() {
                Some("La acción debe ser «command» o «agent»".to_owned())
            } else if action == "command" && !h["action"]["command"].is_string() {
                Some("Falta el comando de la acción".to_owned())
            } else if action == "agent" && !h["action"]["prompt"].is_string() {
                Some("Falta el prompt de la acción".to_owned())
            } else {
                None
            };
            Hook {
                file: file.to_path_buf(),
                index,
                name,
                description: text(h, "description"),
                matcher: text(h, "matcher"),
                enabled: h["enabled"] != false && error.is_none(),
                supported: trigger == SUPPORTED && error.is_none(),
                trigger,
                action,
                error,
            }
        })
        .collect()
}

/// Los hooks de todos los `.json` de la carpeta.
pub fn load(dir: &Path) -> Vec<Hook> {
    super::list(dir)
        .into_iter()
        .filter(|(name, _, is_dir)| !is_dir && name.to_lowercase().ends_with(".json"))
        .filter_map(|(_, path, _)| {
            let content = std::fs::read_to_string(&path).ok()?;
            Some(parse(&path, &content))
        })
        .flatten()
        .collect()
}

/// Cambia el hook número `index` de un archivo con `change` y lo guarda; el resto queda como estaba.
fn edit(file: &Path, index: usize, change: impl FnOnce(&mut Map<String, Value>)) -> Option<()> {
    let mut data: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    change(data.get_mut("hooks")?.get_mut(index)?.as_object_mut()?);
    let text = serde_json::to_string_pretty(&data).ok()?;
    std::fs::write(file, text + "\n").ok()
}

pub fn set_enabled(file: &Path, index: usize, enabled: bool) -> Result<(), String> {
    edit(file, index, |h| {
        h.insert("enabled".into(), enabled.into());
    })
    .ok_or_else(|| "No se pudo cambiar el hook: revisa el archivo".to_owned())
}

/// El hook número `index` de un archivo, tal como está escrito.
pub fn read(file: &Path, index: usize) -> Option<Value> {
    let data: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    data["hooks"].get(index).filter(|h| h.is_object()).cloned()
}

/// Guarda lo editado en su sitio: pone los campos del formulario y respeta lo demás (`enabled`, `confirm`…).
pub fn replace(file: &Path, index: usize, fields: Map<String, Value>) -> Option<()> {
    edit(file, index, |h| {
        for key in ["description", "matcher", "timeout"] {
            h.shift_remove(key);
        }
        for (key, value) in fields {
            h.insert(key, value);
        }
    })
}

/// Un hook ejecuta comandos del repositorio: solo en los proyectos que el usuario ha autorizado.
const TRUSTED_KEY: &str = "hooks_trusted";

fn trusted_list() -> Vec<Value> {
    storage::setting(TRUSTED_KEY)
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub fn is_trusted(project: &Path) -> bool {
    trusted_list()
        .iter()
        .any(|p| p.as_str() == project.to_str())
}

pub fn set_trusted(project: &Path, on: bool) {
    let mut list = trusted_list();
    list.retain(|p| p.as_str() != project.to_str());
    if on {
        list.push(project.to_string_lossy().into_owned().into());
    }
    storage::set_setting(TRUSTED_KEY, list.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_keeps_the_rest_of_the_file() {
        let file = std::env::temp_dir().join(format!("tutti-hooks-{}.json", std::process::id()));
        std::fs::write(
            &file,
            r#"{"version":"v1","hooks":[{"name":"a","trigger":"Stop","action":{"type":"agent","prompt":"p"},"confirm":true},{"trigger":"Nope"}]}"#,
        )
        .unwrap();
        set_enabled(&file, 0, false).unwrap();
        let content = std::fs::read_to_string(&file).unwrap();
        let hooks = parse(&file, &content);
        assert!(!hooks[0].enabled && !hooks[0].supported && hooks[0].error.is_none());
        assert_eq!(hooks[1].name, "#2");
        assert!(hooks[1].error.is_some());
        // El orden de las claves no cambia.
        assert!(content.find("\"version\"") < content.find("\"hooks\""));
        assert!(content.contains("\"confirm\": true"));
        let mut fields = Map::new();
        fields.insert("name".into(), "b".into());
        replace(&file, 0, fields).unwrap();
        assert_eq!(read(&file, 0).unwrap()["name"], "b");
        assert_eq!(read(&file, 0).unwrap()["enabled"], false);
        assert!(set_enabled(&file, 5, true).is_err());
        let _ = std::fs::remove_file(file);
    }
}
