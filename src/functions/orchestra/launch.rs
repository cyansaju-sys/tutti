//! Cómo se arranca cada agente conectado al servidor «tutti», y lo que se lee de su pantalla.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use fancy_regex::Regex;
use serde_json::{Value, json};

use super::server::TOOL_NAMES;
use crate::functions::{mcp, system::storage};

/// La dirección y la clave con las que un agente llega al servidor.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub url: String,
    pub token: String,
}

impl Entry {
    fn bearer(&self) -> String {
        format!("Bearer {}", self.token)
    }
}

/// Argumentos y variables de entorno con los que se abre un agente.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Launch {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Cómo recibe cada agente una tarea inicial como argumento; el resto la recibe escrita.
pub fn prompt_args(command: &str, task: &str) -> Option<Vec<String>> {
    let args: &[&str] = match command {
        "claude" => &[task],
        "opencode" => &["--prompt", task],
        // Antigravity: ejecuta la tarea y sigue en modo interactivo.
        "agy" => &["--prompt-interactive", task],
        _ => return None,
    };
    Some(args.iter().map(|a| (*a).to_owned()).collect())
}

/// Los servidores del `.mcp.json` del proyecto, como los declara OpenCode. Él no lee ese archivo:
/// Tutti se los pasa al abrirlo (como hacía la app anterior) en lugar de escribir un `opencode.json`.
fn opencode_servers(project: &Path) -> serde_json::Map<String, Value> {
    let expand = |text: &str| mcp::probe::expand_vars(text, &|name| std::env::var(name).ok());
    let expand_all = |map: &std::collections::BTreeMap<String, String>| {
        map.iter()
            .map(|(k, v)| (k.clone(), Value::from(expand(v))))
            .collect::<serde_json::Map<_, _>>()
    };
    mcp::mirror::shared_servers(project)
        .iter()
        .filter(|(_, config)| config.get("disabled") != Some(&Value::Bool(true)))
        .map(|(name, config)| {
            let config = config.as_object().cloned().unwrap_or_default();
            let spec = mcp::spec_from_config(name, &config, mcp::Agent::Claude);
            let server = if spec.remote {
                json!({ "type": "remote", "url": expand(&spec.url),
                    "headers": expand_all(&spec.headers) })
            } else {
                let command: Vec<String> = std::iter::once(&spec.command)
                    .chain(&spec.args)
                    .map(|part| expand(part))
                    .collect();
                json!({ "type": "local", "command": command,
                    "environment": expand_all(&spec.env) })
            };
            (name.clone(), server)
        })
        .collect()
}

/// `given` son los argumentos propios del agente (y el del modelo). `project` es la carpeta donde
/// se abre: de su `.mcp.json` salen los servidores que se le pasan a OpenCode.
pub fn build(
    command: &str,
    entry: Option<&Entry>,
    prompt: Option<&str>,
    given: &[String],
    opencode_major: u32,
    project: Option<&Path>,
) -> Launch {
    // La tarea va primero: `--mcp-config` acepta varios valores y se la comería.
    let mut args = prompt
        .and_then(|task| prompt_args(command, task.trim()))
        .unwrap_or_default();
    args.extend_from_slice(given);
    let mut env = Vec::new();
    let mut shared = match project {
        Some(project) if command == "opencode" => opencode_servers(project),
        _ => serde_json::Map::new(),
    };
    let Some(entry) = entry else {
        if !shared.is_empty() {
            let config = if opencode_major >= 2 {
                args.insert(0, "--standalone".to_owned());
                json!({ "mcp": { "servers": shared } })
            } else {
                json!({ "mcp": shared })
            };
            env.push(("OPENCODE_CONFIG_CONTENT".to_owned(), config.to_string()));
        }
        return Launch { args, env };
    };
    let owned = |items: &[&str]| items.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
    match command {
        "claude" => {
            let config = json!({ "mcpServers": { "tutti": {
                "type": "http", "url": entry.url, "headers": { "Authorization": entry.bearer() } } } });
            args.extend(owned(&[
                "--mcp-config",
                &config.to_string(),
                "--allowedTools",
            ]));
            args.extend(TOOL_NAMES.iter().map(|t| format!("mcp__tutti__{t}")));
        }
        "opencode" => {
            let server = json!({ "type": "remote", "url": entry.url,
                "headers": { "Authorization": entry.bearer() } });
            shared.insert("tutti".to_owned(), server);
            let config = if opencode_major >= 2 {
                // La 2.x comparte un servicio entre todos sus clientes: `--standalone` da a este
                // panel uno propio y así su clave no llega a los demás.
                args.insert(0, "--standalone".to_owned());
                json!({ "mcp": { "servers": shared }, "permission": { "tutti_*": "allow" } })
            } else {
                json!({ "mcp": shared })
            };
            env.push(("OPENCODE_CONFIG_CONTENT".to_owned(), config.to_string()));
        }
        "codex" => {
            // `-c` sobrescribe su config.toml solo en este proceso; la clave va por entorno.
            let mut conf = Vec::new();
            for (key, value) in [
                ("url", entry.url.as_str()),
                ("bearer_token_env_var", "TUTTI_MCP_TOKEN"),
                ("default_tools_approval_mode", "approve"),
            ] {
                let value = Value::from(value);
                conf.extend(owned(&["-c", &format!("mcp_servers.tutti.{key}={value}")]));
            }
            conf.append(&mut args);
            args = conf;
            env.push(("TUTTI_MCP_TOKEN".to_owned(), entry.token.clone()));
        }
        // El puente que se registra en Antigravity lee estas dos.
        "agy" => {
            env.push(("TUTTI_MCP_URL".to_owned(), entry.url.clone()));
            env.push(("TUTTI_MCP_AUTH".to_owned(), entry.bearer()));
        }
        _ => {}
    }
    Launch { args, env }
}

/// Argumento con el que Tutti actúa de puente stdio para Antigravity (ver `bridge`).
pub const BRIDGE_ARG: &str = "--mcp-bridge";

/// El `mcp_config.json` con el servidor «tutti» al día; `None` si ya estaba bien. Respeta que el
/// usuario lo haya desactivado.
fn with_bridge(mut config: mcp::Object, exe: &str) -> Option<mcp::Object> {
    let servers = config.entry("mcpServers").or_insert_with(|| json!({}));
    if !servers.is_object() {
        *servers = json!({});
    }
    let old = &servers["tutti"];
    let entry =
        json!({ "command": exe, "args": [BRIDGE_ARG], "disabled": old["disabled"] == json!(true) });
    if *old == entry {
        return None;
    }
    servers["tutti"] = entry;
    Some(config)
}

fn agy_config() -> PathBuf {
    mcp::home().join(".gemini/config/mcp_config.json")
}

/// Registra el puente en Antigravity, que no admite configuración por proceso.
pub fn ensure_agy_bridge() -> Result<(), String> {
    let exe = crate::functions::system::bundle::executable()
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .into_owned();
    let file = agy_config();
    let config = match std::fs::read_to_string(&file) {
        // Un archivo que no se entiende no se pisa.
        Ok(text) if !text.trim().is_empty() => {
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?
        }
        _ => mcp::Object::new(),
    };
    match with_bridge(config, &exe) {
        Some(next) => mcp::write_json(&file, &next),
        None => Ok(()),
    }
}

/// El config.toml de Codex sin la copia del puente de la app anterior; `None` si no la hay.
fn without_bridge_copy(text: &str) -> Option<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    let servers = doc.get_mut("mcp_servers")?.as_table_like_mut()?;
    let ours = servers.get("tutti")?.as_table_like()?;
    let is_bridge = ours.contains_key("command")
        && ours.get("args").is_some_and(|a| {
            let args = a.to_string();
            args.contains("mcp-bridge.mjs") || args.contains(BRIDGE_ARG)
        });
    if !is_bridge {
        return None;
    }
    servers.remove("tutti");
    Some(doc.to_string())
}

/// Un «tutti» por stdio en el archivo de Codex impide pasarle el suyo por `-c`.
pub fn drop_codex_bridge_copy(file: &Path) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(());
    };
    match without_bridge_copy(&text) {
        Some(next) => mcp::write_atomic(file, &next),
        None => Ok(()),
    }
}

/// «opencode v2.0.21» -> 2. Si no se puede leer se asume la 2.
fn parse_major(output: &str) -> u32 {
    output
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find_map(|word| word.split_once('.')?.0.parse().ok())
        .unwrap_or(2)
}

static OPENCODE_MAJOR: OnceLock<u32> = OnceLock::new();

/// Versión principal de OpenCode. La primera vez lo ejecuta: llamar antes desde un hilo.
pub fn read_opencode_major(exe: &Path) -> u32 {
    *OPENCODE_MAJOR.get_or_init(|| {
        super::models::output_of(exe, &["--version"], std::time::Duration::from_secs(4))
            .map_or(2, |out| parse_major(&out))
    })
}

/// La ya leída, sin ejecutar nada.
pub fn opencode_major() -> u32 {
    OPENCODE_MAJOR.get().copied().unwrap_or(2)
}

pub fn enabled() -> bool {
    storage::setting("orchestration") != Some(Value::Bool(false))
}

/// ¿Aparece el comienzo de la tarea en la pantalla? Se comparan solo letras y números: así se
/// reconoce aunque la pantalla la parta o la rodee de bordes.
pub fn task_shown(screen: &str, task: &str) -> bool {
    let squash = |t: &str| -> String {
        t.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let head: String = squash(task).chars().take(30).collect();
    squash(screen).contains(&head)
}

// Avisos con los que los agentes piden permiso o una respuesta antes de seguir.
const ASKING: &str = r"(?i)(do you want to (proceed|make this edit|create|run|allow)|allow (once|always|execution|this|command)|permission (required|needed)|approve (this|command|edit)|waiting for (your )?(approval|confirmation|input)|press enter to continue|\(y/n\)|\[y/n\]|\(yes/no\)|do you (trust|want to (apply|continue|save|delete|overwrite|execute))|(apply|accept|approve) (these |this |the )?(changes?|edits?|plan)\?|(requires?|needs?) (your )?(approval|permission|confirmation)|(enter|press enter) to (confirm|select|approve)|esc to (cancel|reject)|\byes,? (and )?(allow|don't ask)|\b(trust|confiar en) (this|esta) (folder|carpeta)|¿(quieres|deseas|permitir|confías)|permitir (una vez|siempre)|(aprobar|aceptar) (el |este |estos |los |las |la )?(cambios?|plan)\?|requiere (tu )?(aprobación|permiso|confirmación))";
const ASKING_ROWS: usize = 15;

/// ¿El agente está parado esperando una respuesta? Solo mira el final de la pantalla.
pub fn awaiting_input(screen: &str) -> bool {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    let lines: Vec<&str> = screen.lines().collect();
    let tail = lines[lines.len().saturating_sub(ASKING_ROWS)..].join("\n");
    PATTERN
        .get_or_init(|| Regex::new(ASKING).ok())
        .as_ref()
        .is_some_and(|r| r.is_match(&tail).unwrap_or(false))
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/launch.rs"]
mod tests;
