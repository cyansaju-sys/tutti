//! AGENTS.md (el estándar que leen los agentes) apuntando a la carpeta de Tutti con un bloque marcado, y
//! cuánto contexto reciben. El bloque es lo único que Tutti toca; el resto del archivo es del usuario.

use std::path::{Path, PathBuf};

use super::steering::{self, Inclusion};
use super::{dir_name, tutti_dir};

const START: &str = "<!-- tutti:start -->";
const END: &str = "<!-- tutti:end -->";

/// Dónde empieza y acaba el bloque (con su salto de línea final).
fn block_range(text: &str) -> Option<(usize, usize)> {
    let from = text.find(START)?;
    let mut to = from + text[from..].find(END)? + END.len();
    if text[to..].starts_with('\n') {
        to += 1;
    }
    Some((from, to))
}

pub fn strip_block(text: &str) -> String {
    match block_range(text) {
        Some((a, b)) => format!("{}{}", &text[..a], &text[b..]),
        None => text.to_owned(),
    }
}

/// El bloque: dice qué hay en la carpeta de Tutti (la que use el proyecto).
pub fn block(project: &Path) -> String {
    let dir = dir_name(project);
    format!(
        "{START}\n## Contexto del proyecto (Tutti)\n\nEste proyecto guarda lo que necesitas saber en `{dir}/`, y lo mantiene Tutti (no edites este bloque a mano). Léelo antes de empezar y consúltalo cuando aplique a lo que haces. Se versiona con git: así todo el equipo comparte lo mismo. Las subcarpetas solo aparecen cuando se añade algo desde la pestaña Tutti.\n\n- `{dir}/specs/`: las especificaciones, una carpeta por spec con `requirements.md` (qué debe hacer), `design.md` (cómo) y `tasks.md` (las tareas, como casillas).\n- `{dir}/docs/`: documentación por categorías (Diátaxis): `tutorials`, `how-to`, `reference` y `explanation`.\n- `{dir}/steering/`: guías para los agentes. `contexto.md` es el contexto del proyecto. Una cabecera `inclusion: always | fileMatch | manual | auto` dice cuándo se entrega cada una.\n- `{dir}/hooks/`: un `.json` por hook, en el formato de Kiro. No se ejecutan hasta que se permiten en el proyecto.\n- `{dir}/skills/`: habilidades reutilizables (una carpeta por skill, con su `SKILL.md`).\n- `{dir}/settings.json`: los permisos del proyecto.\n{END}\n"
    )
}

pub struct Pointer {
    pub file: PathBuf,
    pub exists: bool,
    pub has_block: bool,
    pub up_to_date: bool,
    /// Tiene texto además del bloque.
    pub own_content: bool,
}

pub fn state(project: &Path) -> Pointer {
    let file = project.join("AGENTS.md");
    let exists = file.exists();
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let range = block_range(&text);
    Pointer {
        exists,
        has_block: range.is_some(),
        up_to_date: range.is_some_and(|(a, b)| text[a..b] == block(project)),
        own_content: !strip_block(&text).trim().is_empty(),
        file,
    }
}

/// Crea AGENTS.md con el bloque, o lo añade o actualiza sin tocar el resto.
pub fn write(project: &Path) -> Result<PathBuf, String> {
    let file = project.join("AGENTS.md");
    let io = |e: std::io::Error| e.to_string();
    let text = if file.exists() {
        std::fs::read_to_string(&file).map_err(io)?
    } else {
        String::new()
    };
    let block = block(project);
    let next = match block_range(&text) {
        Some((a, b)) => format!("{}{block}{}", &text[..a], &text[b..]),
        None if text.trim().is_empty() => block,
        None => format!("{}\n\n{block}", text.trim_end()),
    };
    if next != text {
        std::fs::write(&file, next).map_err(io)?;
    }
    Ok(file)
}

/// Quita el bloque; si el archivo se queda vacío, lo borra.
pub fn remove(project: &Path) -> Result<(), String> {
    let file = project.join("AGENTS.md");
    if !file.exists() {
        return Ok(());
    }
    let io = |e: std::io::Error| e.to_string();
    let rest = strip_block(&std::fs::read_to_string(&file).map_err(io)?);
    let rest = rest.trim_end();
    if rest.is_empty() {
        std::fs::remove_file(&file).map_err(io)
    } else {
        std::fs::write(&file, format!("{rest}\n")).map_err(io)
    }
}

/// Algo que reciben los agentes, con su tamaño.
pub struct Source {
    pub file: PathBuf,
    pub name: String,
    pub chars: usize,
    /// Solo el steering: cuándo se entrega y si va entero.
    pub mode: Option<(Inclusion, bool)>,
}

impl Source {
    pub fn tokens(&self) -> usize {
        self.chars.div_ceil(4)
    }
}

/// El texto de un archivo de contexto, o vacío si no dice nada propio.
fn read_context(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let text = strip_block(&text).trim().to_owned();
    let untouched = [
        "Lo que escribas aquí lo leen",
        "What you write here is read by",
    ]
    .iter()
    .any(|t| text.contains(t) && text.len() < 300);
    if untouched || text.contains(&format!("/steering/{}", steering::CONTEXT_FILE)) {
        String::new()
    } else {
        text
    }
}

/// El del `steering/` de Tutti si existe; si no, el AGENTS.md que ya tenga contenido propio.
fn context_file(project: &Path) -> PathBuf {
    let own = tutti_dir(project)
        .join("steering")
        .join(steering::CONTEXT_FILE);
    let agents = project.join("AGENTS.md");
    if own.exists() || read_context(&agents).is_empty() {
        own
    } else {
        agents
    }
}

/// Lo que entra del proyecto (sin las preferencias globales): su contexto y el steering.
pub fn sources(project: &Path) -> Vec<Source> {
    let mut out = Vec::new();
    let file = context_file(project);
    let text = read_context(&file);
    if !text.is_empty() {
        out.push(Source {
            name: file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            chars: text.chars().count(),
            file,
            mode: None,
        });
    }
    let mut docs = steering::load(&tutti_dir(project), steering::global_dir().as_deref());
    docs.retain(|d| d.global || d.base != steering::CONTEXT_FILE);
    let changed = if docs.iter().any(|d| d.inclusion == Inclusion::FileMatch) {
        crate::functions::git::status(project)
            .map(|s| s.files.into_iter().map(|f| f.path).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    for part in steering::assemble(project, docs, &changed, steering::budget()) {
        out.push(Source {
            name: part.steering.base.clone(),
            file: part.steering.file.clone(),
            chars: part.chars,
            mode: Some((part.steering.inclusion, part.full)),
        });
    }
    out
}

#[cfg(test)]
#[path = "../../../tests/functions/tutti/agents_md.rs"]
mod tests;
