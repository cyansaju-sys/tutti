//! Lo que se le pasa a `tutti` al abrirlo: una carpeta es el proyecto; un archivo abre su
//! repositorio git (o su carpeta, si no está en ninguno) y el archivo.

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct Target {
    pub project: PathBuf,
    pub file: Option<PathBuf>,
}

/// `None` si no existe.
pub fn target(arg: &str, cwd: &Path) -> Option<Target> {
    let path = cwd.join(arg).canonicalize().ok()?;
    if path.is_dir() {
        return Some(Target {
            project: path,
            file: None,
        });
    }
    let folder = path.parent()?;
    let project = folder
        .ancestors()
        .find(|a| a.join(".git").exists())
        .unwrap_or(folder)
        .to_path_buf();
    Some(Target {
        project,
        file: Some(path),
    })
}

#[cfg(test)]
#[path = "../../../tests/functions/system/cli.rs"]
mod tests;
