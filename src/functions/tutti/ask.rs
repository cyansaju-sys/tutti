//! Lo que se le pide a un agente desde la sección Tutti: a cuál, con qué texto y los archivos que se
//! dejan preparados para que los rellene. No dibuja nada.

use std::path::{Path, PathBuf};

use super::roadmap::{Roadmap, Status};
use super::{Data, agents_md, dir_name, ensure_dir, spec_name, tutti_dir};
use crate::functions::ai::agents::Agent;
use crate::i18n::{t, tv};

/// El agente al que se le pide: Claude Code si está instalado; si no, el primero.
pub fn preferred(agents: &[Agent]) -> Option<&Agent> {
    agents
        .iter()
        .find(|a| a.command == "claude")
        .or_else(|| agents.first())
}

/// El texto de una petición, con la carpeta que use el proyecto (`.tutti` o `.agents`). Lo que
/// escribe el usuario va al final de `vars`, para que no se le sustituya nada.
fn fill(project: &Path, key: &str, vars: &[(&str, &str)]) -> String {
    let mut all = vec![("dir", dir_name(project))];
    all.extend_from_slice(vars);
    tv(key, &all)
}

pub fn hook(project: &Path, idea: &str) -> String {
    fill(project, "prompt.hook", &[("idea", idea.trim())])
}

/// Crear la spec de lo que se pide; el agente hace la carpeta y sus tres archivos.
pub fn plan(project: &Path, description: &str) -> String {
    let name = spec_name(description);
    let name = if name.is_empty() { "spec" } else { &name };
    fill(
        project,
        "prompt.plan",
        &[("name", name), ("description", description.trim())],
    )
}

pub fn apply(project: &Path, name: &str) -> String {
    fill(project, "prompt.apply", &[("name", name)])
}

pub fn foundation(project: &Path) -> String {
    fill(project, "prompt.foundation", &[])
}

pub fn skill(project: &Path, folder: &str, description: &str) -> String {
    fill(
        project,
        "prompt.skill",
        &[("folder", folder), ("description", description.trim())],
    )
}

/// Deja `docs/overview.md` con su plantilla (si no existe) y pide que lo rellene.
pub fn overview(project: &Path) -> Result<String, String> {
    let file = ensure_dir(project, "docs")?.join("overview.md");
    if !file.exists() {
        std::fs::write(file, t("prompt.overviewTemplate")).map_err(|e| e.to_string())?;
    }
    Ok(fill(project, "prompt.overview", &[]))
}

pub fn draft_roadmap(project: &Path, rel: &str) -> String {
    fill(project, "prompt.roadmap", &[("file", rel)])
}

/// Cada fase con su avance y, desde la actual, lo que no está hecho.
fn summary(map: &Roadmap) -> String {
    let mut lines = Vec::new();
    for (pi, phase) in map.phases.iter().enumerate() {
        let (done, total) = phase.progress();
        let mark = if map.current == Some(pi) { "▶ " } else { "" };
        lines.push(format!("{mark}{} ({done}/{total})", phase.title));
        if map.current.is_some_and(|current| pi < current) {
            continue;
        }
        for (ii, it) in phase.items.iter().enumerate() {
            if it.status == Status::Done {
                continue;
            }
            let label = t(match it.status {
                Status::Done => "prompt.rm.done",
                Status::Active => "prompt.rm.active",
                Status::Pending => "prompt.rm.pending",
                Status::Unknown => "prompt.rm.unknown",
            });
            let name = match &it.change {
                Some(change) if *change != it.text => format!("`{change}` {}", it.text),
                Some(change) => format!("`{change}`"),
                None => it.text.clone(),
            };
            let tasks = if it.status == Status::Active && it.total > 0 {
                format!(" {}/{}", it.done, it.total)
            } else {
                String::new()
            };
            let next = if map.next == Some((pi, ii)) {
                format!(" ← {}", t("prompt.rm.next"))
            } else {
                String::new()
            };
            lines.push(format!("  - {name} [{label}{tasks}]{next}"));
        }
    }
    lines.join("\n")
}

/// «¿Dónde nos quedamos?».
pub fn resume(project: &Path, map: &Roadmap) -> String {
    let summary = summary(map);
    fill(
        project,
        "prompt.resume",
        &[("file", &map.rel), ("summary", &summary)],
    )
}

/// Rellenar AGENTS.md sin copiar lo que ya está en la carpeta de Tutti.
pub fn fill_agents_md(project: &Path, data: &Data) -> String {
    let dir = dir_name(project);
    let mut found = Vec::new();
    let names = |list: Vec<&str>| list.join(", ");
    let steering: Vec<&str> = data
        .steering
        .iter()
        .filter(|(e, info)| !e.is_dir && info.as_ref().is_none_or(|i| !i.global))
        .map(|(e, _)| e.name.as_str())
        .collect();
    if !steering.is_empty() {
        found.push(format!("{dir}/steering/ ({})", names(steering)));
    }
    if !data.docs.is_empty() {
        found.push(format!("{dir}/docs/"));
    }
    if !data.specs.is_empty() {
        found.push(format!("{dir}/specs/"));
    }
    let skills: Vec<&str> = data
        .skills
        .iter()
        .filter(|e| e.is_dir)
        .map(|e| e.name.as_str())
        .collect();
    if !skills.is_empty() {
        found.push(format!("{dir}/skills/ ({})", names(skills)));
    }
    let found = if found.is_empty() {
        String::new()
    } else {
        fill(
            project,
            "prompt.agentsMdFound",
            &[("found", &found.join(", "))],
        )
    };
    fill(project, "prompt.agentsMd", &[("found", &found)])
}

/// Dónde va el contexto del proyecto: `steering/contexto.md` si ya existe; si no, el AGENTS.md que
/// tenga algo propio; y si no, el primero.
pub fn context_file(project: &Path) -> PathBuf {
    let own = tutti_dir(project).join("steering/contexto.md");
    let agents = project.join("AGENTS.md");
    let real = std::fs::read_to_string(&agents).is_ok_and(|raw| {
        let body = agents_md::strip_block(&raw);
        !body.contains("/steering/contexto.md") && (!body.trim().is_empty() || body == raw)
    });
    if own.exists() || !real { own } else { agents }
}

/// ¿Generar el contexto pisaría algo escrito a mano? Las plantillas sin tocar no cuentan.
pub fn context_written(project: &Path) -> bool {
    let text = std::fs::read_to_string(context_file(project)).unwrap_or_default();
    let templates = [
        "Lo que escribas aquí lo leen",
        "What you write here is read by",
    ];
    !text.trim().is_empty() && !templates.iter().any(|t| text.contains(t))
}

/// Prepara la carpeta y pide que redacte el contexto.
pub fn context(project: &Path) -> Result<String, String> {
    let file = context_file(project);
    let agents = file == project.join("AGENTS.md");
    if !agents {
        ensure_dir(project, "steering")?;
    }
    let rel = file.strip_prefix(project).unwrap_or(&file);
    let mut prompt = tv(
        "ctx.terminalPrompt",
        &[("file", &rel.to_string_lossy().replace('\\', "/"))],
    );
    if agents {
        prompt.push_str(t("prompt.keepBlock"));
    }
    Ok(prompt)
}

#[cfg(test)]
#[path = "../../../tests/functions/tutti/ask.rs"]
mod tests;
