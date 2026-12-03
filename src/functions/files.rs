//! Operaciones del explorador sobre el disco, con las reglas de la app anterior: nunca pisan algo
//! que ya exista y borrar manda a la papelera.

use crate::i18n::{t, tv};

use std::path::{Path, PathBuf};

/// Un nombre simple: sin separadores ni «..», para no salir nunca de la carpeta.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && !name.contains(['/', '\\', '\0'])
        && name != "."
        && name != ".."
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// También cuenta un enlace roto.
fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// La ruta de `name` dentro de `dir`, si el nombre vale y está libre.
fn free_target(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err(t("m.fs.badName").into());
    }
    let target = dir.join(name);
    if exists(&target) {
        return Err(tv("m.fs.exists", &[("name", name)]));
    }
    Ok(target)
}

fn into_itself(path: &Path, dir: &Path) -> Result<(), String> {
    if dir.starts_with(path) {
        let name = file_name(path);
        return Err(tv("m.fs.moveInto", &[("name", &name)]));
    }
    Ok(())
}

pub fn create(dir: &Path, name: &str, is_dir: bool) -> Result<PathBuf, String> {
    let target = free_target(dir, name)?;
    let result = if is_dir {
        std::fs::create_dir(&target)
    } else {
        std::fs::File::create_new(&target).map(drop)
    };
    result.map(|()| target).map_err(|e| e.to_string())
}

/// Cambia el nombre dentro de la misma carpeta; devuelve la ruta nueva.
pub fn rename(path: &Path, name: &str) -> Result<PathBuf, String> {
    if file_name(path) == name {
        return Ok(path.to_path_buf());
    }
    let target = free_target(path.parent().ok_or(t("fs.noParent"))?, name)?;
    std::fs::rename(path, &target)
        .map(|()| target)
        .map_err(|e| e.to_string())
}

/// Mueve a la carpeta `dir`; devuelve la ruta nueva (la misma si ya estaba ahí).
pub fn move_into(path: &Path, dir: &Path) -> Result<PathBuf, String> {
    if path.parent() == Some(dir) {
        return Ok(path.to_path_buf());
    }
    into_itself(path, dir)?;
    let target = free_target(dir, &file_name(path))?;
    std::fs::rename(path, &target)
        .map(|()| target)
        .map_err(|e| e.to_string())
}

/// Copia a la carpeta `dir`; si el nombre está ocupado añade « (2)», « (3)»…
pub fn copy_into(path: &Path, dir: &Path) -> Result<PathBuf, String> {
    into_itself(path, dir)?;
    let name = file_name(path);
    // «.env» no tiene extensión: es todo nombre.
    let (stem, tail) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    let mut target = dir.join(&name);
    let mut n = 2;
    while exists(&target) {
        target = dir.join(format!("{stem} ({n}){tail}"));
        n += 1;
    }
    copy_tree(path, &target).map(|()| target).map_err(|e| {
        tv(
            "fs.copyError",
            &[("name", &name), ("error", &e.to_string())],
        )
    })
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = from.symlink_metadata()?.file_type();
    // Un enlace se copia como enlace: seguirlo podría dar vueltas sin fin.
    #[cfg(unix)]
    if kind.is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    if !kind.is_dir() {
        return std::fs::copy(from, to).map(drop);
    }
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        copy_tree(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

pub fn trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| {
        let name = file_name(path);
        tv(
            "fs.trashError",
            &[("name", &name), ("error", &e.to_string())],
        )
    })
}

/// Tope para no quedarse listando una carpeta enorme.
const MAX_FILES: usize = 20_000;

/// Los archivos del proyecto (rutas relativas): sin lo que ignora git; sin repositorio, todos menos
/// las carpetas de dependencias y compilados.
pub fn project_files(root: &Path) -> Vec<String> {
    let listed = crate::functions::git::run(root, &["ls-files", "-co", "--exclude-standard", "-z"]);
    let mut found: Vec<String> = match listed {
        Ok(out) => out
            .split('\0')
            .filter(|p| !p.is_empty() && root.join(p).is_file())
            .take(MAX_FILES)
            .map(str::to_owned)
            .collect(),
        Err(_) => walk(root),
    };
    found.sort();
    found
}

fn walk(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if found.len() >= MAX_FILES {
                return found;
            }
            let name = entry.file_name();
            // Sin seguir enlaces: podrían dar vueltas.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if name != ".git" && name != "node_modules" && name != "target" {
                    pending.push(entry.path());
                }
            } else if let Ok(relative) = entry.path().strip_prefix(root) {
                found.push(relative.display().to_string());
            }
        }
    }
    found
}

/// Quita las rutas que ya van dentro de otra carpeta de la lista.
pub fn outermost(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter(|p| !paths.iter().any(|o| o != *p && p.starts_with(o)))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operations_never_overwrite() {
        let root = std::env::temp_dir().join(format!("tutti-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        assert!(create(&root, "../fuera", false).is_err());
        let dir = create(&root, "carpeta", true).unwrap();
        let file = create(&root, "a.txt", false).unwrap();
        std::fs::write(&file, "hola").unwrap();
        assert!(create(&root, "a.txt", false).is_err());

        let copy = copy_into(&file, &root).unwrap();
        assert_eq!(file_name(&copy), "a (2).txt");
        assert!(rename(&copy, "a.txt").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hola");

        let moved = move_into(&file, &dir).unwrap();
        assert!(moved.is_file() && !file.exists());
        assert!(move_into(&dir, &dir).is_err());
        assert!(copy_into(&dir, &dir).is_err());
        let twin = copy_into(&dir, &root).unwrap();
        assert!(twin.join("a.txt").is_file());

        assert_eq!(outermost(&[moved, dir.clone(), twin.clone()]), [dir, twin]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
