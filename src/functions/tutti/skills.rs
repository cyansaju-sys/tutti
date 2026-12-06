//! Importar una skill que ya está en otra carpeta (una con su `SKILL.md`) sin pisar nada.

use std::path::{Path, PathBuf};

use super::ensure_dir;
use crate::i18n::tv;

/// Una skill es pequeña: así no se copia por error medio disco.
const MAX_FILES: usize = 200;
const MAX_BYTES: u64 = 5 * 1024 * 1024;
const SKIP: [&str; 2] = [".git", "node_modules"];

/// Los archivos de la carpeta (relativos), o `None` si es demasiado grande.
fn files(root: &Path) -> std::io::Result<Option<Vec<PathBuf>>> {
    let mut found = Vec::new();
    let mut bytes = 0;
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if SKIP.iter().any(|s| entry.file_name() == *s) {
                continue;
            }
            // Los enlaces no se siguen: podrían salirse de la carpeta.
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                bytes += entry.metadata()?.len();
                if let Ok(rel) = entry.path().strip_prefix(root) {
                    found.push(rel.to_path_buf());
                }
                if found.len() > MAX_FILES || bytes > MAX_BYTES {
                    return Ok(None);
                }
            }
        }
    }
    Ok(Some(found))
}

/// Copia la carpeta a `skills/<nombre>` y devuelve su `SKILL.md`.
pub fn import(project: &Path, source: &Path) -> Result<PathBuf, String> {
    let io = |e: std::io::Error| e.to_string();
    let source = source.canonicalize().map_err(io)?;
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| crate::i18n::t("m.skill.notDir").to_owned())?;
    let error = |key: &str| tv(key, &[("name", &name)]);
    let skill = std::fs::read_dir(&source)
        .map_err(io)?
        .flatten()
        .map(|e| e.file_name())
        .find(|n| n.to_string_lossy().eq_ignore_ascii_case("skill.md"))
        .ok_or_else(|| error("m.skill.noSkillMd"))?;
    let skills = ensure_dir(project, "skills")?;
    let skills = skills.canonicalize().map_err(io)?;
    if source.starts_with(&skills) || skills.starts_with(&source) {
        return Err(error("m.skill.already"));
    }
    let target = skills.join(&name);
    if target.exists() {
        return Err(error("m.fs.exists"));
    }
    if !copy(&source, &target).map_err(io)? {
        return Err(error("m.skill.tooBig"));
    }
    Ok(target.join(skill))
}

/// Copia una carpeta pequeña (sin `.git` ni `node_modules`). `false` si es demasiado grande, y
/// entonces no copia nada.
pub fn copy(source: &Path, target: &Path) -> std::io::Result<bool> {
    let Some(found) = files(source)? else {
        return Ok(false);
    };
    std::fs::create_dir_all(target)?;
    for rel in found {
        let to = target.join(&rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(source.join(&rel), to)?;
    }
    Ok(true)
}

#[cfg(test)]
#[path = "../../../tests/functions/tutti/skills.rs"]
mod tests;
