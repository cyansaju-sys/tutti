//! Las menciones «#tipo:nombre» del chat: lo que hay en el proyecto para elegir y, al enviar, las
//! indicaciones que se añaden al mensaje para que el agente sepa dónde leer lo nombrado.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::functions::orchestra::{plan, powers};
use crate::functions::tutti::{self, roadmap, steering};
use crate::functions::{editor::files, git, mcp, system::storage};
use crate::i18n::t;

/// A partir de aquí el diff se recorta.
const MAX_DIFF: usize = 20_000;

/// Los grupos de las listas «#» y «/».
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Group {
    Specs,
    Roles,
    Changes,
    File,
    Dir,
    Roadmap,
    Docs,
    Hooks,
    Steering,
    Powers,
    Skills,
    Mcp,
}

/// Los de «#», en el orden en que se listan.
pub const HASH: [Group; 10] = [
    Group::Specs,
    Group::Roles,
    Group::Changes,
    Group::File,
    Group::Dir,
    Group::Roadmap,
    Group::Docs,
    Group::Hooks,
    Group::Steering,
    Group::Powers,
];

/// Los de «/», delante de los comandos. Los MCP no van aquí: «/mcp» abre su propio diálogo.
pub const SLASH: [Group; 1] = [Group::Skills];

impl Group {
    /// Como se escribe para abrir su lista.
    pub fn id(self) -> &'static str {
        match self {
            Group::Specs => "specs",
            Group::Roles => "roles",
            Group::Changes => "changes",
            Group::File => "file",
            Group::Dir => "dir",
            Group::Roadmap => "roadmap",
            Group::Docs => "docs",
            Group::Hooks => "hooks",
            Group::Steering => "steering",
            Group::Powers => "powers",
            Group::Skills => "skills",
            Group::Mcp => "mcp",
        }
    }

    /// El tipo de la mención que deja en la caja.
    pub fn kind(self) -> &'static str {
        match self {
            Group::Specs => "spec",
            Group::Roles => "role",
            Group::Changes => "diff",
            Group::Roadmap => "road",
            Group::Docs => "doc",
            Group::Hooks => "hook",
            Group::Powers => "power",
            Group::Skills => "skill",
            other => other.id(),
        }
    }

    /// El grupo escrito como «#specs:» o «#spec:».
    pub fn parse(word: &str) -> Option<Group> {
        HASH.into_iter()
            .chain(SLASH)
            .find(|g| g.id() == word || g.kind() == word)
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::Specs => "chat.groupSpecs",
            Group::Roles => "chat.groupRoles",
            Group::Changes => "chat.groupChanges",
            Group::File => "chat.groupFile",
            Group::Dir => "chat.groupDir",
            Group::Roadmap => "chat.groupRoadmap",
            Group::Docs => "chat.groupDocs",
            Group::Hooks => "chat.groupHooks",
            Group::Steering => "chat.groupSteering",
            Group::Powers => "chat.groupPowers",
            Group::Skills => "chat.groupSkills",
            Group::Mcp => "chat.groupMcp",
        }
    }
}

/// ¿Es de las carpetas de configuración de los agentes (`.tutti`, `.agents`)? «#file» y «#dir» no
/// las listan.
pub fn is_agent_config(name: &str) -> bool {
    let first = name.split('/').next().unwrap_or_default();
    matches!(first, ".tutti" | ".agents")
}

/// ¿Se puede crear desde la lista algo de este grupo que aún no existe?
pub fn can_create(group: Group) -> bool {
    matches!(group, Group::Specs | Group::Docs | Group::Steering)
}

/// El nombre con el que se crearía lo escrito en la lista de `group` (vacío si no sirve).
pub fn new_name(group: Group, text: &str) -> String {
    match group {
        Group::Specs => tutti::spec_name(text),
        Group::Steering => tutti::slug(text),
        Group::Docs => match text.split_once('/') {
            Some((category, rest)) if tutti::DOC_CATEGORIES.contains(&category) => {
                let rest = tutti::slug(rest);
                if rest.is_empty() {
                    rest
                } else {
                    format!("{category}/{rest}")
                }
            }
            _ => match tutti::slug(text) {
                name if name.is_empty() => name,
                name => format!("how-to/{name}"),
            },
        },
        _ => String::new(),
    }
}

/// Crea lo que `new_name` devolvió, vacío, en la carpeta de Tutti del proyecto.
pub fn create(project: &Path, group: Group, name: &str) -> Result<(), String> {
    match group {
        Group::Specs => tutti::create_spec(project, name).map(drop),
        Group::Steering => tutti::create_steering(project, name).map(drop),
        Group::Docs => {
            let (category, rest) = name.split_once('/').unwrap_or(("how-to", name));
            tutti::create_doc(project, category, rest).map(drop)
        }
        _ => Err(String::new()),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub name: String,
    pub detail: String,
}

fn item(name: impl Into<String>, detail: impl Into<String>) -> Item {
    Item {
        name: name.into(),
        detail: detail.into(),
    }
}

/// Un nombre sin espacios, para que la mención sea una sola palabra.
fn one_word(text: &str) -> String {
    let short: String = text.chars().take(80).collect();
    short.split_whitespace().collect::<Vec<_>>().join("_")
}

/// La descripción de la cabecera (`description:`) de un Markdown.
fn description(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    text.lines()
        .take_while(|l| !l.starts_with('#'))
        .find_map(|l| l.strip_prefix("description:"))
        .map(|d| d.trim().trim_matches(['"', '\'']).to_owned())
        .unwrap_or_default()
}

/// Las carpetas de skills: las del proyecto y las del usuario.
fn skill_dirs(project: &Path) -> Vec<PathBuf> {
    let home = mcp::home();
    vec![
        tutti::tutti_dir(project).join("skills"),
        home.join(".claude").join("skills"),
        home.join(".codex").join("skills"),
        home.join(".agents").join("skills"),
        home.join(".copilot").join("skills"),
        project.join(".opencode").join("skills"),
        home.join(".config").join("opencode").join("skills"),
    ]
}

/// Lo que se puede mencionar y está fuera del proyecto (skills, steering y powers de todos): el agente
/// puede leerlo sin preguntar. De la configuración de Tutti solo esas carpetas, nunca los ajustes.
pub fn readable_dirs(project: &Path) -> Vec<PathBuf> {
    skill_dirs(project)
        .into_iter()
        .chain(steering::global_dir())
        .chain(storage::config_dir().map(|d| d.join("powers")))
        .filter(|d| !d.starts_with(project) && d.is_dir())
        .collect()
}

fn skill_file(dir: &Path) -> Option<PathBuf> {
    tutti::list(dir)
        .into_iter()
        .find(|(name, _, _)| name.eq_ignore_ascii_case("skill.md"))
        .map(|(_, path, _)| path)
}

fn docs(dir: &Path, prefix: &str, depth: u8, out: &mut Vec<Item>) {
    for (name, path, is_dir) in tutti::list(dir) {
        if is_dir && depth < 2 {
            docs(&path, &format!("{prefix}{name}/"), depth + 1, out);
        } else if let Some(stem) = name.strip_suffix(".md") {
            out.push(item(
                format!("{prefix}{stem}"),
                prefix.trim_end_matches('/'),
            ));
        }
    }
}

/// Lo que hay en el proyecto de ese grupo.
pub fn items(project: &Path, group: Group) -> Vec<Item> {
    match group {
        Group::Specs => tutti::read_data(project)
            .specs
            .into_iter()
            .map(|s| {
                let progress = if s.total > 0 {
                    format!("{}/{}", s.done, s.total)
                } else {
                    String::new()
                };
                item(s.name, progress)
            })
            .collect(),
        Group::Roles => plan::roles(project)
            .into_iter()
            .map(|r| item(r.name, r.title))
            .collect(),
        Group::Changes => {
            let Some(status) = git::status(project) else {
                return Vec::new();
            };
            if status.files.is_empty() {
                return Vec::new();
            }
            let all = item("all", status.files.len().to_string());
            let each = status
                .files
                .iter()
                .map(|f| item(f.path.clone(), f.code.to_string()));
            std::iter::once(all).chain(each).collect()
        }
        Group::File => files::project_files(project)
            .into_iter()
            .map(|f| item(f, ""))
            .collect(),
        Group::Dir => {
            let mut seen = HashSet::new();
            let mut dirs: Vec<Item> = files::project_files(project)
                .iter()
                .flat_map(|f| f.match_indices('/').map(|(at, _)| f[..=at].to_owned()))
                .filter(|d| seen.insert(d.clone()))
                .map(|d| item(d, ""))
                .collect();
            dirs.sort_by(|a, b| a.name.cmp(&b.name));
            dirs
        }
        Group::Roadmap => roadmap::state(project)
            .phases
            .iter()
            .flat_map(|p| p.items.iter().map(move |i| (p, i)))
            .map(|(p, i)| item(one_word(i.change.as_ref().unwrap_or(&i.text)), &p.title))
            .collect(),
        Group::Docs => {
            let mut out = Vec::new();
            docs(&tutti::tutti_dir(project).join("docs"), "", 0, &mut out);
            out
        }
        Group::Hooks => tutti::read_data(project)
            .hooks
            .into_iter()
            .filter(|h| h.error.is_none())
            .map(|h| {
                let detail = if h.description.is_empty() {
                    h.trigger
                } else {
                    h.description
                };
                item(one_word(&h.name), detail)
            })
            .collect(),
        Group::Steering => steering::load(
            &tutti::tutti_dir(project),
            steering::global_dir().as_deref(),
        )
        .into_iter()
        .map(|s| item(stem(&s.base).to_owned(), s.description))
        .collect(),
        Group::Powers => powers::installed(Some(project))
            .into_iter()
            .map(|(p, _)| item(p.name, p.description))
            .collect(),
        Group::Skills => {
            let mut seen = HashSet::new();
            skill_dirs(project)
                .iter()
                .flat_map(|dir| tutti::list(dir))
                .filter_map(|(name, path, is_dir)| {
                    let file = skill_file(&path).filter(|_| is_dir)?;
                    seen.insert(name.clone())
                        .then(|| item(name, description(&file)))
                })
                .collect()
        }
        Group::Mcp => {
            // Primero los de esta carpeta, luego los compartidos y al final los globales: si un
            // nombre está en dos, vale el más cercano al proyecto.
            let rank = |scope: mcp::Scope| match scope {
                mcp::Scope::Project => 0,
                mcp::Scope::Shared => 1,
                mcp::Scope::Global => 2,
            };
            let mut servers = mcp::list(Some(project));
            servers.retain(|s| !s.disabled);
            servers.sort_by_key(|s| rank(s.scope));
            let mut seen = HashSet::new();
            servers
                .into_iter()
                .filter(|s| seen.insert(s.name.clone()))
                .map(|s| {
                    let scope = t(&format!("mcp.scope.{}", s.scope.id()));
                    item(s.name, format!("{scope} · {}", s.target))
                })
                .collect()
        }
    }
}

/// El diff de lo que no está confirmado (de un archivo o de todo), recortado si es enorme.
fn diff(project: &Path, name: &str) -> Option<String> {
    // Sin confirmaciones todavía, se compara con el índice.
    let head = git::run(project, &["rev-parse", "--verify", "HEAD"]).is_ok();
    let mut args = vec!["diff"];
    if head {
        args.push("HEAD");
    }
    // Las rutas son desde la raíz del repositorio, que puede estar por encima del proyecto.
    let path = format!(":/{name}");
    if name != "all" {
        args.extend(["--", &path]);
    }
    let mut text = git::run(project, &args).ok()?.trim().to_owned();
    if text.is_empty() {
        if name == "all" {
            return None;
        }
        text = format!("(archivo nuevo sin seguimiento: léelo en {name})");
    }
    if let Some((at, _)) = text.char_indices().nth(MAX_DIFF) {
        text.truncate(at);
        text.push_str("\n… (recortado; ejecuta git diff para ver el resto)");
    }
    Some(text)
}

/// El nombre de un steering sin la extensión: es el que lleva la mención.
fn stem(base: &str) -> &str {
    base.strip_suffix(".md")
        .or_else(|| base.strip_suffix(".MD"))
        .unwrap_or(base)
}

/// Como `describe`, pero una spec, un doc o un steering que aún no existe se crea (vacío) al enviar,
/// no al elegirlo en la lista: así no queda un archivo suelto si se cambia de idea, y el agente
/// sabe que ya está creado y no hace otro.
fn describe_or_create(project: &Path, kind: &str, name: &str) -> Option<String> {
    if let Some(line) = describe(project, kind, name) {
        return Some(line);
    }
    let group = Group::parse(kind).filter(|g| can_create(*g))?;
    if new_name(group, name) != name {
        return None;
    }
    create(project, group, name).ok()?;
    let line = describe(project, kind, name)?;
    Some(format!(
        "{line} Acaba de crearse vacío: escribe ahí su contenido y no crees otro archivo con otro nombre, aunque este tenga una errata."
    ))
}

/// Una indicación por mención, o `None` si no existe lo que nombra.
fn describe(project: &Path, kind: &str, name: &str) -> Option<String> {
    let dir = tutti::tutti_dir(project);
    let rel = |p: &Path| p.strip_prefix(project).unwrap_or(p).display().to_string();
    Some(match kind {
        "role" => {
            plan::roles(project).iter().find(|r| r.name == name)?;
            let file = dir.join("agents").join(format!("{name}.md"));
            format!("Rol «{name}»: lee {} y trabaja según ese rol.", rel(&file))
        }
        "spec" => {
            let spec = dir.join("specs").join(name);
            spec.is_dir().then_some(())?;
            format!(
                "Spec «{name}»: está en {} (requirements.md, design.md y tasks.md); léelos antes de actuar y marca las tareas de tasks.md al terminarlas.",
                rel(&spec)
            )
        }
        "road" => {
            let state = roadmap::state(project);
            let (phase, item) = state
                .phases
                .iter()
                .flat_map(|p| p.items.iter().map(move |i| (p, i)))
                .find(|(_, i)| one_word(i.change.as_ref().unwrap_or(&i.text)) == name)?;
            format!(
                "Ítem del roadmap «{}» (fase «{}»); el roadmap está en {}.",
                item.text, phase.title, state.rel
            )
        }
        "doc" => {
            let file = dir.join("docs").join(format!("{name}.md"));
            file.is_file().then_some(())?;
            format!(
                "Documento «{name}»: lee {} y úsalo como referencia.",
                rel(&file)
            )
        }
        "diff" => {
            let which = if name == "all" {
                String::new()
            } else {
                format!(" de {name}")
            };
            format!(
                "Cambios sin confirmar{which} (git diff):\n```diff\n{}\n```",
                diff(project, name)?
            )
        }
        "hook" => {
            let hook = tutti::read_data(project)
                .hooks
                .into_iter()
                .find(|h| one_word(&h.name) == name)?;
            format!(
                "Hook «{}»: su definición está en {}.",
                hook.name,
                rel(&hook.file)
            )
        }
        "steering" => {
            let doc = steering::load(
                &tutti::tutti_dir(project),
                steering::global_dir().as_deref(),
            )
            .into_iter()
            .find(|s| stem(&s.base) == name)?;
            format!(
                "Steering «{name}»: lee {} y sigue sus indicaciones.",
                rel(&doc.file)
            )
        }
        "power" => {
            let (power, _) = powers::installed(Some(project))
                .into_iter()
                .find(|(p, _)| p.name == name)?;
            format!(
                "Power «{name}»: está en {}; revisa lo que trae y úsalo.",
                rel(&power.dir)
            )
        }
        "skill" => {
            let skill = skill_dirs(project)
                .into_iter()
                .map(|d| d.join(name))
                .find(|d| d.is_dir())?;
            format!(
                "Skill «{name}»: está en {}; léela (SKILL.md) y aplícala.",
                rel(&skill)
            )
        }
        "mcp" => format!("Servidor MCP «{name}»: usa sus herramientas para esta tarea."),
        "file" => format!("Archivo {name}: léelo."),
        "dir" => format!("Carpeta {name}: revisa su contenido."),
        _ => return None,
    })
}

/// Dónde están las menciones («@ruta» y «#tipo:nombre»), para resaltarlas.
pub fn spans(text: &str) -> Vec<std::ops::Range<usize>> {
    text.split_whitespace()
        .filter(|word| match word.split_at_checked(1) {
            // «@@» de un diff no es una mención.
            Some(("@", path)) => {
                path.starts_with(|c: char| c.is_alphanumeric() || "._~/\"".contains(c))
            }
            Some(("#", rest)) => rest
                .split_once(':')
                .is_some_and(|(kind, name)| Group::parse(kind).is_some() && !name.is_empty()),
            _ => false,
        })
        .map(|word| {
            // `word` es un trozo de `text`: su posición sale de la dirección.
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            start..start + word.len()
        })
        .collect()
}

/// Lo mismo sobre una fila de la terminal, un carácter por columna: cuáles son de una mención.
pub fn columns(row: &[char]) -> Vec<bool> {
    let text: String = row.iter().collect();
    let spans = spans(&text);
    text.char_indices()
        .map(|(at, _)| spans.iter().any(|s| s.contains(&at)))
        .collect()
}

/// El mensaje con un bloque final que explica cada mención; sin menciones queda igual.
pub fn expand(project: &Path, text: &str) -> String {
    let mut seen = HashSet::new();
    let lines: Vec<String> = text
        .split_whitespace()
        .filter_map(|word| word.strip_prefix('#')?.split_once(':'))
        // Un nombre con «..» podría salirse de la carpeta.
        .filter(|(_, name)| !name.is_empty() && !name.contains(".."))
        .filter(|mention| seen.insert(*mention))
        .filter_map(|(kind, name)| describe_or_create(project, kind, name))
        .map(|line| format!("- {line}"))
        .collect();
    if lines.is_empty() {
        return text.to_owned();
    }
    format!(
        "{text}\n\n---\nReferencias del proyecto:\n{}",
        lines.join("\n")
    )
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/mentions.rs"]
mod tests;
