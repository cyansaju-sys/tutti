//! Escribir el archivo de un rol desde su formulario. De lo que ya hubiera en él se conserva lo
//! que el formulario no conoce: otras claves de la cabecera, el texto suelto y más secciones.

use std::path::{Path, PathBuf};

use super::plan::{Role, role_file};
use crate::functions::tutti;
use crate::i18n::{t, tv};

const KEYS: [&str; 5] = ["name", "difficulty", "depends-on", "agent", "model"];

/// Un trozo `##`: su título y lo que sigue.
struct Section {
    heading: String,
    body: String,
}

/// La cabecera, el texto antes de la primera sección y las secciones.
fn split(text: &str) -> (Vec<String>, String, Vec<Section>) {
    let text = text.replace("\r\n", "\n");
    let (head, body) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .unwrap_or(("", &text));
    let extra = head
        .lines()
        .filter(|l| !l.split_once(':').is_some_and(|(k, _)| KEYS.contains(&k)))
        .filter(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .collect();
    let mut intro = String::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut titled = false;
    for line in body.lines() {
        if line.starts_with("## ") {
            sections.push(Section {
                heading: line.to_owned(),
                body: String::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            section.body.push_str(line);
            section.body.push('\n');
        } else if !titled && line.starts_with("# ") {
            titled = true;
        } else {
            intro.push_str(line);
            intro.push('\n');
        }
    }
    (extra, intro, sections)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn render(role: &Role, original: &str) -> String {
    let (extra, intro, old) = split(original);
    let mut head = vec![
        format!("name: {}", role.name),
        format!("difficulty: {}", one_line(&role.difficulty)),
        format!("depends-on: {}", role.depends_on.join(", ")),
        format!("agent: {}", one_line(&role.agent)),
        format!("model: {}", one_line(&role.model)),
    ];
    head.extend(extra);
    let mut blocks = vec![format!("# {}", one_line(&role.title))];
    if !intro.trim().is_empty() {
        blocks.push(intro.trim().to_owned());
    }
    let ours = [
        ("rf.specialty", &role.specialty),
        ("rf.deliverable", &role.deliverable),
        ("rf.description", &role.description),
    ];
    for (i, (key, value)) in ours.into_iter().enumerate() {
        let heading = old
            .get(i)
            .map_or_else(|| format!("## {}", t(key)), |s| s.heading.clone());
        blocks.push(
            format!("{heading}\n\n{}", value.trim())
                .trim_end()
                .to_owned(),
        );
    }
    for section in old.iter().skip(3) {
        blocks.push(
            format!("{}\n{}", section.heading, section.body)
                .trim_end()
                .to_owned(),
        );
    }
    format!("---\n{}\n---\n\n{}\n", head.join("\n"), blocks.join("\n\n"))
}

/// Guarda el rol en `agents/<nombre>.md`. `editing` es el nombre que tenía; si cambia, el archivo
/// se renombra. No pisa otro rol.
pub fn save(project: &Path, editing: Option<&str>, role: &Role) -> Result<PathBuf, String> {
    let name = tutti::slug(&role.title);
    if name.is_empty() {
        return Err(t("rf.name").to_owned());
    }
    tutti::ensure_dir(project, "agents")?;
    let file = role_file(project, &name);
    let before = editing.map(|old| role_file(project, old));
    // Un rol con el título que ya tenía conserva su archivo aunque no siga la regla del nombre.
    let kept = editing.filter(|old| tutti::slug(old) == name);
    let file = kept.map_or(file, |old| role_file(project, old));
    if before.as_ref() != Some(&file) && file.exists() {
        return Err(tv("m.fs.exists", &[("name", &name)]));
    }
    let original = match &before {
        Some(before) => std::fs::read_to_string(before).map_err(|e| e.to_string())?,
        None => String::new(),
    };
    let role = Role {
        name: kept.map_or_else(|| name.clone(), str::to_owned),
        ..role.clone()
    };
    if let Some(before) = before.filter(|before| *before != file) {
        std::fs::rename(before, &file).map_err(|e| e.to_string())?;
    }
    std::fs::write(&file, render(&role, &original)).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/role_edit.rs"]
mod tests;
