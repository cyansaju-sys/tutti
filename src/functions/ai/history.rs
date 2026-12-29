//! El historial de sesiones de los agentes en el proyecto, que lee el puente. Los nombres
//! propios y las fijadas se guardan en `settings.json`, como en la app anterior.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::functions::{ai::bridge, editor::files, system::storage};
use crate::i18n::t;

const TIMEOUT: Duration = Duration::from_secs(60);
const NAMES: &str = "session_names";
const PINNED: &str = "pinned_sessions";
const DONE: &str = "done_sessions";

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub command: String,
    pub id: String,
    pub title: String,
    pub cwd: PathBuf,
    pub tokens: u64,
    /// Último movimiento, en milisegundos desde 1970.
    pub end: u64,
    pub file: PathBuf,
}

impl Session {
    /// Con la que se guarda en los ajustes.
    pub fn key(&self) -> String {
        format!("{}:{}", self.command, self.id)
    }

    pub fn agent(&self) -> &'static str {
        match self.command.as_str() {
            "codex" => "Codex",
            "opencode" => "OpenCode",
            "agy" => "Antigravity",
            "copilot" => "Copilot CLI",
            "kiro-cli" => "Kiro",
            _ => "Claude Code",
        }
    }

    /// Los argumentos con los que su CLI la retoma.
    pub fn resume_args(&self) -> Vec<String> {
        let flags: &[&str] = match self.command.as_str() {
            "codex" => &["resume"],
            "opencode" => &["--session"],
            "agy" => &["--conversation"],
            "kiro-cli" => &["chat", "--resume-id"],
            // Copilot lo quiere pegado.
            "copilot" => return vec![format!("--resume={}", self.id)],
            _ => &["--resume"],
        };
        let mut args: Vec<String> = flags.iter().map(|f| (*f).to_owned()).collect();
        args.push(self.id.clone());
        args
    }

    /// Las de Antigravity y Copilot están dentro de una base de datos suya: no se borran desde aquí.
    pub fn deletable(&self) -> bool {
        !matches!(self.command.as_str(), "agy" | "copilot")
    }

    /// Si el chat de Tutti sabe mostrarla; si no, se retoma en una terminal.
    pub fn in_chat(&self) -> bool {
        matches!(self.command.as_str(), "claude" | "codex" | "opencode")
    }
}

fn parse(value: &Value) -> Option<Session> {
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
    let (command, id) = (text("command"), text("id"));
    // El id acaba en la línea de órdenes: que no pueda pasar por una opción.
    if id.is_empty() || id.starts_with('-') || command.is_empty() {
        return None;
    }
    let title = text("title");
    Some(Session {
        command,
        id,
        title: if title.is_empty() {
            t("m.us.untitled").to_owned()
        } else {
            title
        },
        cwd: text("cwd").into(),
        tokens: value["tokens"].as_u64().unwrap_or_default(),
        end: value["end"].as_u64().unwrap_or_default(),
        file: text("file").into(),
    })
}

/// Las del proyecto, de la más reciente a la más antigua. Tarda: va en otro hilo.
pub fn load(project: &Path) -> Result<Vec<Session>, String> {
    let result = bridge::call("history", json!({ "project": project }), TIMEOUT)?;
    Ok(result
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse)
        .collect())
}

#[derive(Default)]
pub struct Marks {
    names: Map<String, Value>,
    pinned: Vec<String>,
    /// Las que se dieron por terminadas: van al grupo «Listo» de la columna de chats.
    done: Vec<String>,
}

impl Marks {
    pub fn load() -> Self {
        let names = storage::setting(NAMES).and_then(|v| v.as_object().cloned());
        let pinned = storage::setting(PINNED)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let done = storage::setting(DONE)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        Self {
            names: names.unwrap_or_default(),
            pinned,
            done,
        }
    }

    pub fn title<'a>(&'a self, session: &'a Session) -> &'a str {
        self.names
            .get(&session.key())
            .and_then(Value::as_str)
            .unwrap_or(&session.title)
    }

    pub fn pinned(&self, session: &Session) -> bool {
        self.pinned_key(&session.key())
    }

    /// Como `pinned`, para una conversación abierta: solo se tiene su clave (agente:id).
    pub fn pinned_key(&self, key: &str) -> bool {
        self.pinned.iter().any(|k| k == key)
    }

    /// Las guardadas de un grupo de la columna de chats: sin las de `open`, las terminadas o las que
    /// no lo están según `done`, y las que tengan `filter` en el nombre. Las fijadas van primero.
    pub fn select<'a>(
        &self,
        list: &'a [Session],
        open: &[String],
        filter: &str,
        done: bool,
    ) -> Vec<&'a Session> {
        let filter = filter.to_lowercase();
        let mut found: Vec<&Session> = list
            .iter()
            .filter(|s| !open.contains(&s.id) && self.done(s) == done)
            .filter(|s| self.title(s).to_lowercase().contains(&filter))
            .collect();
        found.sort_by_key(|s| !self.pinned(s));
        found
    }

    pub fn done(&self, session: &Session) -> bool {
        self.done.contains(&session.key())
    }

    /// Da por terminada la sesión con esa clave (agente:id), sin tener su registro a mano.
    pub fn mark_done(&mut self, key: String) {
        if !self.done.contains(&key) {
            self.done.push(key);
            storage::set_setting(DONE, json!(self.done));
        }
    }

    pub fn toggle_done(&mut self, session: &Session) {
        let key = session.key();
        if self.done(session) {
            self.done.retain(|k| *k != key);
        } else {
            self.done.push(key);
        }
        storage::set_setting(DONE, json!(self.done));
    }

    /// Vacío vuelve al nombre original. No toca los archivos del agente.
    pub fn rename(&mut self, session: &Session, name: &str) {
        if name.trim().is_empty() {
            self.names.remove(&session.key());
        } else {
            self.names.insert(session.key(), name.trim().into());
        }
        storage::set_setting(NAMES, self.names.clone().into());
    }

    pub fn toggle_pin(&mut self, key: String) {
        if self.pinned_key(&key) {
            self.pinned.retain(|k| *k != key);
        } else {
            self.pinned.push(key);
        }
        storage::set_setting(PINNED, json!(self.pinned));
    }
}

/// Borra la sesión: manda a la papelera su registro y, en Claude, su carpeta auxiliar. Las de OpenCode
/// están dentro de su base de datos: se borran con su propia orden, nunca el archivo.
pub fn delete(session: &Session) -> Result<(), String> {
    // El archivo sería la base de datos entera.
    if !session.deletable() {
        return Ok(());
    }
    if session.command == "opencode" {
        return delete_opencode(session);
    }
    files::trash(&session.file)?;
    let folder = session.file.with_extension("");
    if session.command == "claude" && folder.is_dir() {
        files::trash(&folder)?;
    }
    Ok(())
}

fn delete_opencode(session: &Session) -> Result<(), String> {
    let program = crate::functions::system::prefs::resolve_executable("opencode")
        .ok_or_else(|| t("m.us.noOpencode").to_owned())?;
    let cwd = if session.cwd.is_dir() {
        session.cwd.clone()
    } else {
        PathBuf::from(".")
    };
    let mut command = std::process::Command::new(program);
    command
        .args(["session", "delete", &session.id])
        .current_dir(cwd);
    let output = crate::functions::system::bundle::quiet(&mut command)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// «ahora», «45m», «23h», «4d».
pub fn ago(end: u64, now: u64) -> String {
    let minutes = now.saturating_sub(end) / 60_000;
    match minutes {
        0 => t("time.now").to_owned(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/ai/history.rs"]
mod tests;
