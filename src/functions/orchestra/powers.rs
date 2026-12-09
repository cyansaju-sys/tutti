//! Powers: carpetas con `plugin.json` (o el `POWER.md` con cabecera del formato anterior) que
//! pueden traer `mcp.json`, `steering/`, `skills/` y una guía. Se cargan solo cuando hacen falta.
//! Viven en `.tutti/powers` (del proyecto) y en la configuración de Tutti (de todos).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::functions::mcp::{self, Spec, manage, probe};
use crate::functions::system::storage;
use crate::functions::tutti::{self, skills, steering};
use crate::i18n::{t, tv};

/// «consultas» y «consultar» comparten «consu»: coinciden aunque cambie la terminación.
const STEM: usize = 5;

pub struct Power {
    pub name: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub dir: PathBuf,
    pub mcp: Vec<Spec>,
}

/// El archivo de la carpeta con ese nombre, sin mirar mayúsculas.
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    tutti::list(dir)
        .into_iter()
        .find(|(n, _, _)| n.to_lowercase() == name)
        .map(|(_, path, _)| path)
}

fn words_of(value: &Value) -> Vec<String> {
    let list: Vec<&str> = match value {
        Value::Array(items) => items.iter().filter_map(Value::as_str).collect(),
        Value::String(text) => text.split(',').collect(),
        _ => Vec::new(),
    };
    list.iter()
        .map(|k| k.trim().trim_matches(['\'', '"']).to_owned())
        .filter(|k| !k.is_empty())
        .collect()
}

/// `keywords: a, b` o `keywords: [a, b]` de la cabecera de POWER.md.
fn header_keywords(raw: &str) -> Vec<String> {
    let head = raw
        .replace("\r\n", "\n")
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---").map(|(head, _)| head.to_owned()))
        .unwrap_or_default();
    head.lines()
        .find_map(|l| l.strip_prefix("keywords:"))
        .map(|line| words_of(&line.trim().trim_matches(['[', ']']).into()))
        .unwrap_or_default()
}

/// Los servidores de `mcp.json` (formato `mcpServers`); `None` si el archivo o alguno no vale.
fn read_mcp(file: &Path) -> Option<Vec<Spec>> {
    let data: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    data["mcpServers"]
        .as_object()?
        .iter()
        .map(|(name, config)| {
            let config = config.as_object().cloned().unwrap_or_default();
            let spec = mcp::spec_from_config(name, &config, mcp::Agent::Claude);
            manage::validate(&spec).ok().map(|()| spec)
        })
        .collect()
}

/// La misma regla que para los nombres de servidores MCP.
pub fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// El Power de una carpeta; `None` si no es válido.
fn parse(dir: &Path) -> Option<Power> {
    let fallback = dir.file_name()?.to_string_lossy().into_owned();
    let (name, description, keywords) = if let Some(plugin) = find_file(dir, "plugin.json") {
        let data: Value = serde_json::from_str(&std::fs::read_to_string(plugin).ok()?).ok()?;
        data.as_object()?;
        let text = |key: &str| data[key].as_str().unwrap_or_default().trim().to_owned();
        (
            text("name"),
            text("description"),
            words_of(&data["keywords"]),
        )
    } else {
        let file = find_file(dir, "power.md")?;
        let raw = std::fs::read_to_string(&file).ok()?;
        let head = steering::parse(&file, &raw, false);
        let name = if head.name.eq_ignore_ascii_case("power") {
            String::new()
        } else {
            head.name
        };
        (name, head.description, header_keywords(&raw))
    };
    let name = if name.is_empty() { fallback } else { name };
    if !valid_name(&name) {
        return None;
    }
    let mcp = match find_file(dir, "mcp.json") {
        Some(file) => read_mcp(&file)?,
        None => Vec::new(),
    };
    Some(Power {
        name,
        description,
        keywords,
        dir: dir.to_path_buf(),
        mcp,
    })
}

fn read_dir(dir: &Path) -> Vec<Power> {
    tutti::list(dir)
        .into_iter()
        .filter(|(name, _, is_dir)| *is_dir && !name.starts_with('.'))
        .filter_map(|(_, path, _)| parse(&path))
        .collect()
}

/// Los del proyecto y los globales; si se llaman igual, manda el del proyecto. Sin carpeta
/// `powers` en el proyecto no hay ninguno: no se ofrece nada que él no use.
pub fn list(project: &Path) -> Vec<Power> {
    let own = tutti::tutti_dir(project).join("powers");
    if !own.is_dir() {
        return Vec::new();
    }
    let mut powers = read_dir(&own);
    if let Some(global) = storage::config_dir() {
        let names: HashSet<String> = powers.iter().map(|p| p.name.clone()).collect();
        let others = read_dir(&global.join("powers"));
        powers.extend(others.into_iter().filter(|p| !names.contains(&p.name)));
    }
    powers
}

/// Los instalados para enseñarlos: los del proyecto (si hay) y los globales (`true`).
pub fn installed(project: Option<&Path>) -> Vec<(Power, bool)> {
    let mut found: Vec<(Power, bool)> = project
        .map(|p| read_dir(&tutti::tutti_dir(p).join("powers")))
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p, false))
        .collect();
    if let Some(global) = storage::config_dir() {
        let names: HashSet<String> = found.iter().map(|(p, _)| p.name.clone()).collect();
        let others = read_dir(&global.join("powers"));
        found.extend(
            others
                .into_iter()
                .filter(|p| !names.contains(&p.name))
                .map(|p| (p, true)),
        );
    }
    found
}

/// Copia la carpeta de un Power al proyecto o, sin él, a la configuración. No pisa nada.
pub fn install(project: Option<&Path>, source: &Path) -> Result<PathBuf, String> {
    let root = match project {
        Some(project) => tutti::ensure_dir(project, "powers")?,
        None => storage::config_dir()
            .ok_or_else(|| t("m.power.needProject").to_owned())?
            .join("powers"),
    };
    install_into(&root, source)
}

fn install_into(root: &Path, source: &Path) -> Result<PathBuf, String> {
    let power = parse(source).ok_or_else(|| {
        let name = source.file_name().unwrap_or_default().to_string_lossy();
        tv("m.power.noPluginJson", &[("name", &name)])
    })?;
    let error = |key: &str| tv(key, &[("name", &power.name)]);
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let target = root.join(&power.name);
    if target.exists() {
        return Err(error("m.fs.exists"));
    }
    if !skills::copy(source, &target).map_err(|e| e.to_string())? {
        return Err(error("m.power.tooBig"));
    }
    Ok(target)
}

/// Lo que trae, para enseñarlo en la lista: «1 MCP · 2 steering · …».
pub fn contents(power: &Power) -> String {
    let count = |folder: &str, wanted: fn(&str, bool) -> bool| {
        tutti::list(&power.dir.join(folder))
            .into_iter()
            .filter(|(name, _, is_dir)| !name.starts_with('.') && wanted(name, *is_dir))
            .count()
    };
    [
        (power.mcp.len(), "MCP"),
        (
            count("steering", |n, dir| !dir && n.ends_with(".md")),
            "steering",
        ),
        (count("skills", |_, dir| dir), "skills"),
        (
            count("hooks", |n, dir| !dir && n.ends_with(".json")),
            "hooks",
        ),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, kind)| format!("{n} {kind}"))
    .collect::<Vec<_>>()
    .join(" · ")
}

/// El archivo que se abre al pulsar un Power: su guía o, si no tiene, su `plugin.json`.
pub fn main_file(power: &Power) -> Option<PathBuf> {
    find_file(&power.dir, "power.md").or_else(|| find_file(&power.dir, "plugin.json"))
}

fn stems(text: &str) -> Vec<String> {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            c => c,
        })
        .collect::<String>()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2)
        .map(|w| w.chars().take(STEM).collect())
        .collect()
}

/// Cuánto encaja un Power con la tarea: sus palabras clave pesan más que el nombre y este más
/// que la descripción.
fn relevance(power: &Power, task: &HashSet<String>) -> usize {
    let hits = |text: &str| {
        let found: HashSet<String> = stems(text)
            .into_iter()
            .filter(|w| task.contains(w))
            .collect();
        found.len()
    };
    hits(&power.keywords.join(" ")) * 3 + hits(&power.name) * 2 + hits(&power.description)
}

/// Una línea por Power. Los que encajan con `task` van primero, con `matches: true`.
pub fn summaries(powers: &[Power], task: &str) -> Vec<Value> {
    let wanted: HashSet<String> = stems(task).into_iter().collect();
    let mut scored: Vec<(usize, &Power)> =
        powers.iter().map(|p| (relevance(p, &wanted), p)).collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored
        .into_iter()
        .map(|(score, p)| {
            let mut line =
                json!({ "name": p.name, "description": p.description, "keywords": p.keywords });
            if score > 0 {
                line["matches"] = true.into();
            }
            line
        })
        .collect()
}

/// La guía de un Power y lo que trae; sus servidores MCP se arrancan solo ahora, para
/// preguntarles sus herramientas. Bloquea.
pub fn guide(project: &Path, name: &str) -> Result<Value, String> {
    let power = list(project)
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| tv("m.power.notFound", &[("name", name)]))?;
    let guide = find_file(&power.dir, "power.md")
        .and_then(|file| {
            let raw = std::fs::read_to_string(&file).ok()?;
            Some(steering::parse(&file, &raw, false).body)
        })
        .unwrap_or_default();
    let steering: Vec<PathBuf> = tutti::list(&power.dir.join("steering"))
        .into_iter()
        .filter(|(n, _, _)| n.to_lowercase().ends_with(".md"))
        .map(|(_, path, _)| path)
        .collect();
    let skills: Vec<PathBuf> = tutti::list(&power.dir.join("skills"))
        .into_iter()
        .filter(|(_, path, _)| find_file(path, "skill.md").is_some())
        .map(|(_, path, _)| path)
        .collect();
    let servers: Vec<Value> = power
        .mcp
        .iter()
        .map(|spec| {
            let result = probe::probe(spec, Some(project));
            let tools: Vec<Value> = result
                .tools
                .iter()
                .map(|t| json!({ "name": t.name, "description": t.description }))
                .collect();
            let mut server = json!({ "name": spec.name, "tools": tools });
            if !result.ok {
                server["error"] = result.message.into();
            }
            server
        })
        .collect();
    Ok(
        json!({ "name": power.name, "guide": guide, "steering": steering, "skills": skills, "mcp": servers }),
    )
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/powers.rs"]
mod tests;
