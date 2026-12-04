//! Agentes de terminal: los conocidos que estén instalados y los que añada el usuario.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::functions::{mcp, prefs, storage};
use crate::i18n::{t, tv};

/// Nombre visible y ejecutable. Los que no estén aquí se añaden como «agente propio».
const KNOWN: [(&str, &str); 21] = [
    ("Claude Code", "claude"),
    ("OpenCode", "opencode"),
    ("Codex", "codex"),
    ("Gemini CLI", "gemini"),
    ("Aider", "aider"),
    ("Cursor Agent", "cursor-agent"),
    ("Goose", "goose"),
    ("Amp", "amp"),
    ("Qwen Code", "qwen"),
    ("Copilot CLI", "copilot"),
    ("Droid", "droid"),
    ("Kimi CLI", "kimi"),
    ("Crush", "crush"),
    ("Kilo Code", "kilo"),
    ("Cline", "cline"),
    ("Plandex", "plandex"),
    ("Auggie", "auggie"),
    ("Forge", "forge"),
    ("Mistral Vibe", "vibe"),
    ("Warp Agent", "oz"),
    ("Kiro", "kiro-cli"),
];
/// El mismo ajuste que usaba la app anterior.
const CUSTOM_KEY: &str = "custom_agents";
const MAX_NAME: usize = 40;

#[derive(Clone, PartialEq, Debug)]
pub struct Agent {
    pub name: String,
    pub command: String,
    pub path: PathBuf,
    pub args: Vec<String>,
    pub custom: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Custom {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
}

fn parse_custom(value: Option<Value>) -> Vec<Custom> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|a| {
            let text = |key| a.get(key).and_then(Value::as_str).map(str::to_owned);
            let args = a.get("args").and_then(Value::as_array);
            Some(Custom {
                name: text("name")?,
                command: text("command")?,
                args: args
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect(),
            })
        })
        .collect()
}

fn custom() -> Vec<Custom> {
    parse_custom(storage::setting(CUSTOM_KEY))
}

fn save(list: &[Custom]) {
    let value: Vec<Value> = list
        .iter()
        .map(|a| json!({ "name": a.name, "command": a.command, "args": a.args }))
        .collect();
    storage::set_setting(CUSTOM_KEY, value.into());
}

/// Los instalados: los conocidos que están en el PATH y los añadidos que sigan existiendo.
pub fn detect() -> Vec<Agent> {
    let mut found: Vec<Agent> = KNOWN
        .iter()
        .filter_map(|&(name, command)| {
            Some(Agent {
                name: name.to_owned(),
                command: command.to_owned(),
                path: prefs::resolve_executable(command)?,
                args: Vec::new(),
                custom: false,
            })
        })
        .collect();
    for a in custom() {
        if found.iter().any(|f| f.command == a.command) {
            continue;
        }
        if let Some(path) = prefs::resolve_executable(&a.command) {
            found.push(Agent {
                name: a.name,
                command: a.command,
                path,
                args: a.args,
                custom: true,
            });
        }
    }
    found
}

/// «mi-agente --modo rapido "con espacios"» en ejecutable y argumentos (admite comillas y `\`).
pub fn split_command(line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == '\\' && q == '"' && chars.peek().is_some() {
                current.extend(chars.next());
            } else {
                current.push(c);
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            started = true;
        } else if c == '\\' && !cfg!(windows) && chars.peek().is_some() {
            current.extend(chars.next());
            started = true;
        } else if c.is_whitespace() {
            if started {
                parts.push(std::mem::take(&mut current));
                started = false;
            }
        } else {
            current.push(c);
            started = true;
        }
    }
    if started {
        parts.push(current);
    }
    parts
}

/// El agente que se quiere añadir, o por qué no se puede.
fn check_new(name: &str, line: &str, existing: &[Custom]) -> Result<Custom, String> {
    let name = name.trim();
    let mut parts = split_command(line.trim()).into_iter();
    let command = parts.next().unwrap_or_default();
    if command.is_empty() {
        return Err(t("m.ag.needCommand").into());
    }
    if name.is_empty() {
        return Err(t("m.ag.needName").into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(t("m.ag.nameLong").into());
    }
    if prefs::resolve_executable(&command).is_none() {
        return Err(tv("m.ag.notFound", &[("command", &command)]));
    }
    if KNOWN.iter().any(|(_, c)| *c == command) || existing.iter().any(|a| a.command == command) {
        return Err(tv("m.ag.exists", &[("command", &command)]));
    }
    Ok(Custom {
        name: name.to_owned(),
        command,
        args: parts.collect(),
    })
}

/// Añade un agente que la app no conocía; devuelve el aviso de que se hizo.
pub fn add(name: &str, line: &str) -> Result<String, String> {
    let mut list = custom();
    let new = check_new(name, line, &list)?;
    let message = tv("m.ag.added", &[("title", &new.name)]);
    list.push(new);
    save(&list);
    Ok(message)
}

pub fn remove(command: &str) {
    let mut list = custom();
    list.retain(|a| a.command != command);
    save(&list);
}

/// Ejecutables en las carpetas del propio usuario (ahí viven casi todos los agentes), para elegir
/// uno al añadir. No se ejecuta ninguno.
pub fn candidates() -> Vec<(String, PathBuf)> {
    let taken: Vec<String> = custom().into_iter().map(|a| a.command).collect();
    let mut out = BTreeMap::new();
    let home = mcp::home();
    for dir in std::env::split_paths(&mcp::extended_path()) {
        if !home.as_os_str().is_empty() && dir.starts_with(&home) {
            executables(&dir, &mut out);
        }
    }
    out.retain(|name, _| !taken.contains(name) && !KNOWN.iter().any(|(_, c)| c == name));
    out.into_iter().collect()
}

fn executables(dir: &Path, out: &mut BTreeMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if prefs::resolve_executable(&path.to_string_lossy()).is_some() {
            let name = entry.file_name().to_string_lossy().into_owned();
            out.entry(name).or_insert(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_command_line_and_validates_new_agents() {
        assert_eq!(
            split_command(r#"mi-agente  --modo "con espacios" a\ b '' "#),
            ["mi-agente", "--modo", "con espacios", "a b", ""]
        );
        let sh = check_new("Mío", "/bin/sh -c ls", &[]).unwrap();
        assert_eq!((sh.command.as_str(), sh.args.len()), ("/bin/sh", 2));
        for (name, line) in [("x", ""), ("", "/bin/sh"), ("x", "/no/existe")] {
            assert!(check_new(name, line, &[]).is_err(), "{name} {line}");
        }
        assert!(check_new("x", "/bin/sh", &[sh]).is_err());
        let saved = json!([{ "name": "A", "command": "a" }, { "name": "sin comando" }]);
        assert_eq!(parse_custom(Some(saved)).len(), 1);
    }
}
