//! Qué modelo usa cada agente y cuáles ofrece.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::assign::tier;
use crate::functions::mcp;

/// Cuánto se lee del final de la sesión de Claude.
const TAIL: u64 = 300_000;
const MODELS_TTL: Duration = Duration::from_secs(5 * 60);
const LIST_TIMEOUT: Duration = Duration::from_secs(15);

/// Último modelo usado en el proyecto según la sesión más reciente de Claude Code.
fn claude_model(cwd: &Path) -> Option<String> {
    let folder: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = mcp::home().join(".claude/projects").join(folder);
    let newest = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
    let mut file = std::fs::File::open(newest.path()).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    last_model(&String::from_utf8_lossy(&bytes))
}

fn last_model(log: &str) -> Option<String> {
    log.rsplit("\"model\":\"")
        .zip(0..log.matches("\"model\":\"").count())
        .filter_map(|(part, _)| part.split_once('"').map(|(model, _)| model))
        .find(|model| !model.is_empty() && !model.starts_with('<'))
        .map(str::to_owned)
}

/// El modelo con el que trabaja el agente en esa carpeta, si se puede saber.
pub fn current(command: &str, cwd: &Path) -> Option<String> {
    (command == "claude").then(|| claude_model(cwd)).flatten()
}

/// El argumento para elegir el modelo al arrancar; el resto se cambia a mano en su interfaz.
pub fn flag(command: &str) -> Option<&'static str> {
    FLAGGED.contains(&command).then_some("--model")
}

pub const FLAGGED: [&str; 8] = [
    "claude",
    "agy",
    "codex",
    "gemini",
    "cursor-agent",
    "auggie",
    "forge",
    "aider",
];

/// Los de los agentes sin comando para listarlos (pueden quedar desfasados).
fn fixed(command: &str) -> &'static [&'static str] {
    match command {
        "claude" => &[
            "fable",
            "opus",
            "sonnet",
            "haiku",
            "claude-fable-5-1",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
            "claude-haiku-5-5",
        ],
        "codex" => &["gpt-5-codex", "gpt-5", "gpt-5-mini", "o3", "o4-mini"],
        "gemini" => &[
            "gemini-2.5-pro",
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
        ],
        _ => &[],
    }
}

/// Los argumentos con los que un agente lista sus modelos y si la salida es una tabla de la que
/// solo vale la primera columna.
fn list_command(command: &str) -> Option<(&'static [&'static str], bool)> {
    match command {
        "opencode" => Some((&["models"], false)),
        "agy" => Some((&["models"], true)),
        "cursor-agent" => Some((&["models"], true)),
        "auggie" => Some((&["--list-models"], true)),
        "crush" => Some((&["models"], false)),
        "forge" => Some((&["list", "model"], false)),
        _ => None,
    }
}

fn without_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
        } else if chars.next() == Some('[') {
            chars.by_ref().find(char::is_ascii_alphabetic);
        }
    }
    out
}

/// Los ids de modelo de la salida de un comando, sin cabeceras ni adornos.
fn parse_list(output: &str, first_column: bool) -> Vec<String> {
    const HEADERS: [&str; 8] = [
        "available",
        "models",
        "model",
        "provider",
        "id",
        "name",
        "fetching",
        "loading",
    ];
    let mut list: Vec<String> = Vec::new();
    for line in without_ansi(output).lines() {
        let line = line.trim();
        let item = if first_column {
            let word = line
                .split(|c: char| c.is_whitespace() || c == '|')
                .find(|w| !w.is_empty())
                .unwrap_or_default();
            let id = word.starts_with(|c: char| c.is_ascii_alphanumeric())
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.:/@+-".contains(c))
                && !HEADERS.contains(&word.to_lowercase().as_str());
            if id { word } else { "" }
        } else if line.chars().all(|c| "-─═+|".contains(c)) {
            ""
        } else {
            line
        };
        if !item.is_empty() && !list.iter().any(|m| m == item) {
            list.push(item.to_owned());
        }
    }
    list
}

/// La salida de un comando que acaba bien y a tiempo.
pub fn output_of(program: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = crate::functions::system::bundle::quiet(&mut Command::new(program))
        .args(args)
        .env("PATH", mcp::extended_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // En otro hilo: así una salida larga no deja al proceso esperando a que se lea.
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).ok().map(|_| text)
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return reader.join().ok().flatten(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Los modelos que ofrece un agente; vacío si no se conocen. Puede tardar: no llamar desde la
/// interfaz.
pub fn available_ids(command: &str, exe: Option<&Path>) -> Vec<String> {
    let Some((args, first_column)) = list_command(command) else {
        return fixed(command).iter().map(|m| (*m).to_owned()).collect();
    };
    type Cache = Mutex<HashMap<String, (Instant, Vec<String>)>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(Cache::default);
    if let Ok(map) = cache.lock()
        && let Some((at, list)) = map.get(command)
        && at.elapsed() < MODELS_TTL
    {
        return list.clone();
    }
    let program = exe.unwrap_or(Path::new(command));
    let list = output_of(program, args, LIST_TIMEOUT)
        .map(|out| parse_list(&out, first_column))
        .unwrap_or_default();
    if !list.is_empty()
        && let Ok(mut map) = cache.lock()
    {
        map.insert(command.to_owned(), (Instant::now(), list.clone()));
    }
    list
}

/// Los modelos con su nivel, como los ve el agente que reparte.
pub fn available(command: &str, exe: Option<&Path>) -> Value {
    available_ids(command, exe)
        .iter()
        .map(|id| json!({ "id": id, "tier": tier(Some(id)).0.id() }))
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/models.rs"]
mod tests;
