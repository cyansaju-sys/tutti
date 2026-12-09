//! Preferencias de la interfaz que se recuerdan entre sesiones (lo que en la app anterior era `localStorage`).
//! Las preferencias de la interfaz se guardan en `ui-state.json`, dentro de la carpeta de configuración de Tutti (`TUTTI_CONFIG_DIR` o `~/.config/tutti`).

use std::path::PathBuf;

pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("TUTTI_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    // En Windows, `%APPDATA%`: donde la dejaba la app anterior.
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .or_else(|| std::env::var_os("APPDATA").filter(|_| cfg!(windows)))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("tutti"))
}

type Map = serde_json::Map<String, serde_json::Value>;

fn read_file(name: &str) -> Map {
    config_dir()
        .and_then(|d| std::fs::read_to_string(d.join(name)).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_file(name: &str, map: &Map) {
    let Some(dir) = config_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(dir.join(name), text);
    }
}

/// Un ajuste de `settings.json` (el archivo que compartimos con la app anterior).
pub fn setting(key: &str) -> Option<serde_json::Value> {
    read_file("settings.json").remove(key)
}

/// Guarda un ajuste sin tocar los demás. El archivo puede llevar claves de MCP: solo lo lee su dueño.
pub fn set_setting(key: &str, value: serde_json::Value) {
    let mut map = read_file("settings.json");
    map.insert(key.to_owned(), value);
    write_file("settings.json", &map);
    #[cfg(unix)]
    if let Some(dir) = config_dir() {
        use std::os::unix::fs::PermissionsExt;
        let only_owner = std::fs::Permissions::from_mode(0o600);
        let _ = std::fs::set_permissions(dir.join("settings.json"), only_owner);
    }
}

/// El valor guardado con esa clave, si lo hay.
pub fn get(key: &str) -> Option<String> {
    read_file("ui-state.json")
        .get(key)?
        .as_str()
        .map(str::to_owned)
}

/// Guarda un valor; si no se puede escribir, no pasa nada (no se recuerda).
pub fn set(key: &str, value: &str) {
    let mut map = read_file("ui-state.json");
    map.insert(key.to_owned(), value.into());
    write_file("ui-state.json", &map);
}

/// El proyecto que se dejó abierto: el ajuste `project` de `settings.json`, el mismo archivo que usaba la app anterior.
pub fn last_project() -> Option<PathBuf> {
    let path = PathBuf::from(read_file("settings.json").get("project")?.as_str()?);
    path.is_dir().then_some(path)
}

/// Los proyectos abiertos hace poco, el último primero.
pub fn recent_projects() -> Vec<PathBuf> {
    read_file("settings.json")
        .get("recent_projects")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|p| p.as_str().map(PathBuf::from))
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default()
}

/// Se cerró la carpeta: la próxima vez no se abre ninguna.
pub fn forget_project() {
    let mut map = read_file("settings.json");
    map.remove("project");
    write_file("settings.json", &map);
}

/// Recuerda el proyecto abierto y lo pone el primero de los recientes (máximo 10), sin tocar el resto de ajustes.
pub fn remember_project(project: &std::path::Path) {
    let mut map = read_file("settings.json");
    let text = project.to_string_lossy().into_owned();
    let mut recent: Vec<serde_json::Value> = vec![text.clone().into()];
    if let Some(old) = map.get("recent_projects").and_then(|v| v.as_array()) {
        recent.extend(old.iter().filter(|p| p.as_str() != Some(&text)).cloned());
    }
    recent.truncate(10);
    map.insert("project".to_owned(), text.into());
    map.insert("recent_projects".to_owned(), recent.into());
    write_file("settings.json", &map);
}

/// Quita un proyecto del historial; no toca nada del disco más que ese ajuste.
pub fn remove_recent(project: &std::path::Path) {
    let mut map = read_file("settings.json");
    drop_recent(&mut map, project);
    write_file("settings.json", &map);
}

fn drop_recent(map: &mut Map, project: &std::path::Path) {
    if let Some(list) = map
        .get_mut("recent_projects")
        .and_then(|v| v.as_array_mut())
    {
        list.retain(|p| p.as_str().map(std::path::Path::new) != Some(project));
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/system/storage.rs"]
mod tests;
