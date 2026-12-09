//! Crear un Power con lo que ya se tiene: servidores MCP, steering, skills y hooks. Todo se
//! copia; los originales no se tocan.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::powers::valid_name;
use crate::functions::mcp::{self, Agent, Scope, Server, Spec};
use crate::functions::system::storage;
use crate::functions::tutti::{self, skills, steering};
use crate::i18n::{t, tv};

/// Lo que se puede meter en un Power nuevo.
#[derive(Default)]
pub struct Sources {
    /// Nombre del servidor y en qué agentes está.
    pub mcp: Vec<(String, Vec<Agent>)>,
    /// Identificador (`alcance:archivo`) y nombre.
    pub steering: Vec<(String, String)>,
    pub skills: Vec<String>,
    pub hooks: Vec<String>,
}

#[derive(Default)]
pub struct Draft {
    pub name: String,
    pub description: String,
    /// Separadas por comas.
    pub keywords: String,
    /// Si las variables y cabeceras de los MCP llevan su valor (pueden ser tokens).
    pub with_values: bool,
    pub mcp: BTreeSet<String>,
    pub steering: BTreeSet<String>,
    pub skills: BTreeSet<String>,
    pub hooks: BTreeSet<String>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        [&self.mcp, &self.steering, &self.skills, &self.hooks]
            .iter()
            .all(|set| set.is_empty())
    }

    pub fn ready(&self) -> bool {
        valid_name(self.name.trim()) && !self.is_empty()
    }
}

/// Los servidores activos; el que la app anterior registraba como «tutti» no es del usuario.
fn servers(project: Option<&Path>) -> Vec<Server> {
    mcp::list(project)
        .into_iter()
        .filter(|s| !s.disabled)
        .filter(|s| !(s.scope == Scope::Global && s.name.eq_ignore_ascii_case("tutti")))
        .collect()
}

fn steering_docs(project: &Path) -> Vec<(String, steering::Steering)> {
    steering::load(
        &tutti::tutti_dir(project),
        steering::global_dir().as_deref(),
    )
    .into_iter()
    .map(|s| {
        let scope = if s.global { "global" } else { "project" };
        (format!("{scope}:{}", s.base), s)
    })
    .collect()
}

fn names(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    tutti::list(dir)
        .into_iter()
        .filter(|(name, _, _)| !name.starts_with('.'))
        .collect()
}

fn skill_names(project: &Path) -> Vec<String> {
    names(&tutti::tutti_dir(project).join("skills"))
        .into_iter()
        .filter(|(_, path, is_dir)| {
            *is_dir
                && tutti::list(path)
                    .iter()
                    .any(|(n, _, _)| n.eq_ignore_ascii_case("skill.md"))
        })
        .map(|(name, _, _)| name)
        .collect()
}

pub fn sources(project: Option<&Path>) -> Sources {
    let mut seen: BTreeMap<String, Vec<Agent>> = BTreeMap::new();
    for s in servers(project) {
        let agents = seen.entry(s.name).or_default();
        if !agents.contains(&s.agent) {
            agents.push(s.agent);
        }
    }
    let mut found = Sources {
        mcp: seen.into_iter().collect(),
        ..Sources::default()
    };
    if let Some(project) = project {
        found.steering = steering_docs(project)
            .into_iter()
            .map(|(id, s)| (id, s.name))
            .collect();
        found.skills = skill_names(project);
        found.hooks = names(&tutti::tutti_dir(project).join("hooks"))
            .into_iter()
            .filter(|(_, _, is_dir)| !is_dir)
            .map(|(name, _, _)| name)
            .collect();
    }
    found
}

/// La entrada de `mcp.json`. Sin `with_values`, las variables y cabeceras quedan vacías.
fn mcp_entry(spec: &Spec, with_values: bool) -> Value {
    let keep = |pairs: &BTreeMap<String, String>| -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| (k.clone(), if with_values { v.as_str() } else { "" }.into()))
            .collect()
    };
    let mut entry = Map::new();
    if spec.remote {
        if spec.sse {
            entry.insert("type".into(), "sse".into());
        }
        entry.insert("url".into(), spec.url.clone().into());
        if !spec.headers.is_empty() {
            entry.insert("headers".into(), keep(&spec.headers).into());
        }
    } else {
        entry.insert("command".into(), spec.command.clone().into());
        if !spec.args.is_empty() {
            entry.insert("args".into(), spec.args.clone().into());
        }
        if !spec.env.is_empty() {
            entry.insert("env".into(), keep(&spec.env).into());
        }
    }
    entry.into()
}

fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").replace('"', "'")
}

fn write(file: &Path, text: &str) -> Result<(), String> {
    std::fs::write(file, text).map_err(|e| e.to_string())
}

fn folder(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| e.to_string())
}

/// Copia lo elegido dentro de `target`. Solo entra lo que de verdad existe en el proyecto, nunca
/// una ruta que venga de fuera.
fn fill(project: Option<&Path>, target: &Path, draft: &Draft) -> Result<(), String> {
    // Un servidor por nombre; si está en `.mcp.json`, esa es la entrada que vale.
    let mut chosen: BTreeMap<String, Server> = BTreeMap::new();
    for s in servers(project) {
        if draft.mcp.contains(&s.name)
            && (s.scope == Scope::Shared || !chosen.contains_key(&s.name))
        {
            chosen.insert(s.name.clone(), s);
        }
    }
    if !chosen.is_empty() {
        let entries: Map<String, Value> = chosen
            .values()
            .map(|s| {
                let spec = mcp::spec_from_config(&s.name, &s.config, s.agent);
                (s.name.clone(), mcp_entry(&spec, draft.with_values))
            })
            .collect();
        let text = serde_json::to_string_pretty(&json!({ "mcpServers": entries }))
            .map_err(|e| e.to_string())?;
        let file = target.join("mcp.json");
        write(&file, &(text + "\n"))?;
        // Puede llevar tokens: solo la lee su dueño.
        #[cfg(unix)]
        if draft.with_values {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
    }
    let Some(project) = project else {
        return Ok(());
    };
    let own = tutti::tutti_dir(project);
    for (id, doc) in steering_docs(project) {
        if draft.steering.contains(&id) {
            let dir = target.join("steering");
            folder(&dir)?;
            std::fs::copy(&doc.file, dir.join(&doc.base)).map_err(|e| e.to_string())?;
        }
    }
    for name in skill_names(project) {
        if draft.skills.contains(&name) {
            let to = target.join("skills").join(&name);
            if !skills::copy(&own.join("skills").join(&name), &to).map_err(|e| e.to_string())? {
                return Err(tv("m.power.tooBig", &[("name", &name)]));
            }
        }
    }
    for (name, path, is_dir) in names(&own.join("hooks")) {
        if !is_dir && draft.hooks.contains(&name) {
            let dir = target.join("hooks");
            folder(&dir)?;
            std::fs::copy(path, dir.join(name)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn create_in(root: &Path, project: Option<&Path>, draft: &Draft) -> Result<PathBuf, String> {
    let name = draft.name.trim();
    if !valid_name(name) {
        return Err(t("m.power.badName").into());
    }
    if draft.is_empty() {
        return Err(t("m.power.empty").into());
    }
    folder(root)?;
    let target = root.join(name);
    // `create_dir` falla si ya existe: así no se pisa nada.
    std::fs::create_dir(&target).map_err(|_| tv("m.fs.exists", &[("name", name)]))?;
    let keywords: Vec<String> = draft
        .keywords
        .split(',')
        .map(one_line)
        .filter(|k| !k.is_empty())
        .collect();
    let description = one_line(&draft.description);
    let mut plugin = json!({ "name": name, "description": description });
    if !keywords.is_empty() {
        plugin["keywords"] = keywords.into();
    }
    let guide = format!("# {name}\n\n{description}");
    let made = fill(project, &target, draft)
        .and_then(|()| write(&target.join("plugin.json"), &format!("{plugin:#}\n")))
        .and_then(|()| write(&target.join("POWER.md"), &format!("{}\n", guide.trim_end())));
    match made {
        Ok(()) => Ok(target),
        Err(e) => {
            // La carpeta es nuestra y está a medias: se quita.
            let _ = std::fs::remove_dir_all(&target);
            Err(e)
        }
    }
}

/// Lo crea en el proyecto o, con `global`, en la configuración de Tutti. Lo que se empaqueta sale
/// siempre del proyecto abierto.
pub fn create(project: Option<&Path>, global: bool, draft: &Draft) -> Result<PathBuf, String> {
    let need = || t("m.power.needProject").to_owned();
    let root = if global {
        storage::config_dir().ok_or_else(need)?.join("powers")
    } else {
        tutti::ensure_dir(project.ok_or_else(need)?, "powers")?
    };
    create_in(&root, project, draft)
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/power_create.rs"]
mod tests;
