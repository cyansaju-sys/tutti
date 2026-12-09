//! El MCP de proyecto de Antigravity y Codex es un espejo de `.mcp.json`, la única fuente: sus servidores
//! locales arrancan con `.tutti/mcp/launch.mjs`, que lee `.mcp.json` en cada arranque; los remotos se
//! apuntan con su URL.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::tutti::dir_name;
use super::{
    Agent, Object, installed, is_remote, mcp_servers, read_json, text_of, write_atomic, write_json,
};

/// El lanzador, en la carpeta de Tutti del proyecto (`.tutti`, o `.agents` si es la que hay).
fn launcher_path(project: &Path) -> String {
    format!("{}/mcp/launch.mjs", dir_name(project))
}

const LAUNCHER: &str = include_str!("launch.mjs");
const PLUGIN: &str = "tutti-mcp";
/// Los plugins, en la misma carpeta.
fn plugins_dir(project: &Path) -> String {
    format!("{}/plugins", dir_name(project))
}

const AGY_LAUNCHER: &str = "${PLUGIN_ROOT}/../../mcp/launch.mjs";

pub fn codex_project_config(project: &Path) -> PathBuf {
    project.join(".codex/config.toml")
}

fn agy_plugin(project: &Path) -> PathBuf {
    project.join(plugins_dir(project)).join(PLUGIN)
}

pub fn agy_plugin_config(project: &Path) -> PathBuf {
    agy_plugin(project).join("mcp_config.json")
}

/// `mcp_config.json` de los plugins del proyecto.
pub fn agy_project_files(project: &Path) -> Vec<PathBuf> {
    [".agents/plugins".to_owned(), plugins_dir(project)]
        .iter()
        .filter_map(|root| std::fs::read_dir(project.join(root)).ok())
        .flat_map(|rd| rd.flatten().map(|d| d.path().join("mcp_config.json")))
        .filter(|f| f.is_file())
        .collect()
}

pub fn shared_servers(project: &Path) -> Object {
    mcp_servers(&project.join(".mcp.json"))
}

/// Si la entrada lanza un servidor de `.mcp.json`, la de allí.
pub fn resolve_entry(project: &Path, entry: Object, shared: &Object) -> Object {
    let launcher = launcher_path(project);
    let launched = (entry.get("command").and_then(Value::as_str) == Some("node"))
        .then(|| entry.get("args")?.as_array())
        .flatten()
        .filter(|a| {
            a.first()
                .and_then(Value::as_str)
                .is_some_and(|p| p == AGY_LAUNCHER || p == launcher)
        })
        .and_then(|a| a.get(1)?.as_str());
    match launched.and_then(|name| shared.get(name)?.as_object()) {
        Some(found) => found.clone(),
        None => entry,
    }
}

fn write_launcher(project: &Path) -> Result<(), String> {
    let file = project.join(launcher_path(project));
    if std::fs::read_to_string(&file).unwrap_or_default() != LAUNCHER {
        write_atomic(&file, LAUNCHER)?;
    }
    Ok(())
}

fn headers_of(entry: &Object) -> Option<&Object> {
    entry.get("headers")?.as_object().filter(|h| !h.is_empty())
}

fn url_value(entry: &Object) -> Value {
    ["url", "httpUrl", "serverUrl"]
        .iter()
        .find_map(|k| entry.get(*k))
        .cloned()
        .unwrap_or_default()
}

/// Declara los plugins de Tutti en `.agents/plugins.json`, conservando lo demás.
fn declare_plugins_dir(project: &Path) -> Result<(), String> {
    let file = project.join(".agents/plugins.json");
    let mut data = read_json(&file);
    let mut list = data
        .get("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let dir = plugins_dir(project);
    let declared = list.iter().any(|e| {
        e["path"]
            .as_str()
            .is_some_and(|p| p.trim_start_matches("./").trim_end_matches('/') == dir)
    });
    if declared {
        return Ok(());
    }
    list.push(json!({ "path": dir }));
    data.insert("entries".into(), list.into());
    write_json(&file, &data)
}

/// Pone `name` en el plugin de Antigravity como está en `.mcp.json`, o lo quita. Solo si Antigravity está
/// instalado o el proyecto ya tiene el plugin.
pub fn mirror_to_agy(project: &Path, name: &str, force: bool) -> Result<(), String> {
    let plugin = agy_plugin(project);
    if !force && !plugin.exists() && !installed(Agent::Agy) {
        return Ok(());
    }
    let shared = shared_servers(project);
    let file = agy_plugin_config(project);
    let mut data = read_json(&file);
    let mut servers = data
        .get("mcpServers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    match shared.get(name).and_then(Value::as_object) {
        Some(entry) => {
            let value = if !is_remote(entry) {
                json!({ "command": "node", "args": [AGY_LAUNCHER, name] })
            } else if let Some(headers) = headers_of(entry) {
                json!({ "url": url_value(entry), "headers": headers })
            } else {
                json!({ "url": url_value(entry) })
            };
            servers.insert(name.to_owned(), value);
        }
        None => {
            if servers.shift_remove(name).is_none() {
                return Ok(());
            }
        }
    }
    data.insert("mcpServers".into(), servers.into());
    declare_plugins_dir(project)?;
    let manifest = plugin.join("plugin.json");
    if !manifest.exists() {
        let mut m = Object::new();
        m.insert("name".into(), PLUGIN.into());
        write_json(&manifest, &m)?;
    }
    write_launcher(project)?;
    write_json(&file, &data)
}

fn toml_key(k: &str) -> String {
    if !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
    {
        k.to_owned()
    } else {
        Value::from(k).to_string()
    }
}

fn toml_string(v: &Value) -> String {
    Value::from(text_of(v)).to_string()
}

/// El bloque `[mcp_servers.<name>]` de Codex.
fn codex_block(project: &Path, name: &str, entry: &Object) -> String {
    let head = format!("[mcp_servers.{}]", toml_key(name));
    if !is_remote(entry) {
        return format!(
            "{head}\ncommand = \"node\"\nargs = [{}, {}]\n",
            toml_string(&launcher_path(project).into()),
            toml_string(&name.into())
        );
    }
    let table = headers_of(entry).map_or_else(String::new, |headers| {
        let lines: Vec<String> = headers
            .iter()
            .map(|(k, v)| format!("{} = {}", toml_key(k), toml_string(v)))
            .collect();
        format!(
            "\n[mcp_servers.{}.http_headers]\n{}\n",
            toml_key(name),
            lines.join("\n")
        )
    });
    format!("{head}\nurl = {}\n{table}", toml_string(&url_value(entry)))
}

/// Quita la tabla `[mcp_servers.<name>]` y sus subtablas sin tocar el resto.
pub fn without_codex_server(text: &str, name: &str) -> String {
    let mut skipping = false;
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(head) = trimmed.strip_prefix('[') {
            let table = head
                .strip_suffix(']')
                .and_then(|h| h.trim().strip_prefix("mcp_servers."));
            skipping = table.is_some_and(|t| {
                let key = match t.strip_prefix('"') {
                    Some(quoted) => quoted.split('"').next().unwrap_or_default(),
                    None => t.split('.').next().unwrap_or_default().trim(),
                };
                key == name
            });
        }
        if !skipping {
            out.push(line);
        }
    }
    let mut joined = out.join("\n");
    while joined.contains("\n\n\n") {
        joined = joined.replace("\n\n\n", "\n\n");
    }
    if text.ends_with('\n') && !joined.is_empty() && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

/// Como `mirror_to_agy`, en `.codex/config.toml`. Codex solo habla Streamable HTTP: un SSE no se le pone.
pub fn mirror_to_codex(project: &Path, name: &str, force: bool) -> Result<(), String> {
    let file = codex_project_config(project);
    if !force && !file.exists() && !installed(Agent::Codex) {
        return Ok(());
    }
    let shared = shared_servers(project);
    let entry = shared
        .get(name)
        .and_then(Value::as_object)
        .filter(|e| e.get("type").and_then(Value::as_str) != Some("sse"));
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let rest = without_codex_server(&text, name);
    let rest = rest.trim_end();
    let next = match entry {
        Some(entry) => {
            if !is_remote(entry) {
                write_launcher(project)?;
            }
            let gap = if rest.is_empty() { "" } else { "\n\n" };
            format!("{rest}{gap}{}", codex_block(project, name, entry))
        }
        None if rest == text.trim_end() => return Ok(()),
        None => format!("{rest}\n"),
    };
    write_atomic(&file, &next)
}

#[cfg(test)]
#[path = "../../../tests/functions/mcp/mirror.rs"]
mod tests;
