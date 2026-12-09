//! La hora de los mensajes del usuario, guardada aparte porque el historial de las sesiones no la trae.
//! Va en `chat-times.json`, en la carpeta de configuración: sesión → una hora (segundos Unix) por mensaje, en orden; 0 es «no se sabe».

use crate::functions::system::storage::config_dir;
use serde_json::{Map, Value, json};

const FILE: &str = "chat-times.json";

fn read() -> Map<String, Value> {
    config_dir()
        .and_then(|d| std::fs::read_to_string(d.join(FILE)).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Las horas guardadas de una sesión, en el orden de sus mensajes del usuario.
pub fn load(session: &str) -> Vec<u64> {
    read()
        .get(session)
        .and_then(Value::as_array)
        .map(|list| list.iter().map(|v| v.as_u64().unwrap_or(0)).collect())
        .unwrap_or_default()
}

/// Guarda las horas de una sesión sin tocar las de las demás.
pub fn save(session: &str, times: &[u64]) {
    let Some(dir) = config_dir() else { return };
    let mut map = read();
    map.insert(session.to_owned(), json!(times));
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string(&map) {
        let _ = std::fs::write(dir.join(FILE), text);
    }
}
