//! Ramas y árboles de trabajo.

use crate::i18n::{t, tv};
use std::path::{Path, PathBuf};

use super::run;

#[derive(Clone, Debug, Default)]
pub struct Branch {
    pub name: String,
    pub current: bool,
    pub remote: bool,
    pub time: i64,
    pub author: String,
    pub hash: String,
    pub subject: String,
}

/// Todas las ramas, de la más reciente a la más antigua.
pub fn list(root: &Path) -> Result<Vec<Branch>, String> {
    let out = run(
        root,
        &[
            "branch",
            "-a",
            "--format=%(refname)%09%(HEAD)%09%(committerdate:unix)%09%(authorname)%09%(objectname:short)%09%(contents:subject)",
        ],
    )?;
    let mut found: Vec<Branch> = out
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(6, '\t');
            let full = f.next()?;
            let (name, remote) = match full.strip_prefix("refs/heads/") {
                Some(name) => (name, false),
                None => (full.strip_prefix("refs/remotes/")?, true),
            };
            let current = f.next()? == "*";
            (!name.ends_with("/HEAD")).then(|| Branch {
                name: name.to_owned(),
                current,
                remote,
                time: f.next().and_then(|t| t.parse().ok()).unwrap_or(0),
                author: f.next().unwrap_or_default().to_owned(),
                hash: f.next().unwrap_or_default().to_owned(),
                subject: f.next().unwrap_or_default().to_owned(),
            })
        })
        .collect();
    found.sort_by_key(|b| std::cmp::Reverse(b.time));
    Ok(found)
}

/// Nombre que git acepta para una rama o una etiqueta.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "._/-".contains(c))
        && !name.contains("..")
        && !name.contains("//")
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
}

/// Cambia a una rama; si es remota, crea la local que la sigue.
pub fn checkout(root: &Path, name: &str, remote: bool) -> Result<(), String> {
    let args: &[&str] = if remote {
        &["switch", "--track", name]
    } else {
        &["switch", name]
    };
    run(root, args).map(drop)
}

/// Se coloca en una rama o commit sin crear ninguna (HEAD suelto).
pub fn checkout_detached(root: &Path, reference: &str) -> Result<(), String> {
    if reference.starts_with('-') {
        return Err(t("m.git.badRef").into());
    }
    run(root, &["switch", "--detach", reference]).map(drop)
}

/// Crea una rama (desde `base`, o desde donde se está) y se cambia a ella.
pub fn create(root: &Path, name: &str, base: Option<&str>) -> Result<(), String> {
    if !valid_name(name) {
        return Err(t("m.git.badBranch").into());
    }
    if base.is_some_and(|b| b.starts_with('-')) {
        return Err(t("m.git.badBase").into());
    }
    let mut args = vec!["switch", "--no-track", "-c", name];
    args.extend(base);
    run(root, &args).map(drop)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worktree {
    pub path: PathBuf,
    /// `None` con HEAD suelto.
    pub branch: Option<String>,
    pub hash: String,
    pub main: bool,
    pub current: bool,
    pub locked: bool,
    pub prunable: bool,
}

/// Salida de `git worktree list --porcelain`: un bloque por árbol y el primero es el principal.
fn parse_worktrees(out: &str, here: &Path) -> Vec<Worktree> {
    let mut found: Vec<Worktree> = out
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .enumerate()
        .map(|(i, block)| {
            let mut w = Worktree {
                main: i == 0,
                ..Worktree::default()
            };
            for line in block.lines() {
                let (key, value) = line.split_once(' ').unwrap_or((line, ""));
                match key {
                    "worktree" => w.path = PathBuf::from(value),
                    "HEAD" => w.hash = value.chars().take(7).collect(),
                    "branch" => w.branch = Some(value.trim_start_matches("refs/heads/").to_owned()),
                    "locked" => w.locked = true,
                    "prunable" => w.prunable = true,
                    _ => {}
                }
            }
            w
        })
        .collect();
    // El abierto es el más profundo que contiene la carpeta del proyecto.
    if let Some(w) = found
        .iter_mut()
        .filter(|w| here.starts_with(&w.path))
        .max_by_key(|w| w.path.as_os_str().len())
    {
        w.current = true;
    }
    found
}

pub fn worktrees(root: &Path) -> Vec<Worktree> {
    run(root, &["worktree", "list", "--porcelain"])
        .map(|out| parse_worktrees(&out, root))
        .unwrap_or_default()
}

/// Junto al repositorio, en `<repo>.worktrees/<rama>`, para no ensuciar el proyecto.
fn worktree_folder(main: &Path, branch: &str) -> PathBuf {
    let name = main
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    main.with_file_name(format!("{name}.worktrees"))
        .join(branch.replace('/', "-"))
}

/// Crea un árbol para una rama (nueva o existente) y devuelve su carpeta.
pub fn add_worktree(root: &Path, branch: &str, new: bool) -> Result<PathBuf, String> {
    if !valid_name(branch) {
        return Err(t("m.git.badBranch").into());
    }
    let main = worktrees(root)
        .into_iter()
        .find(|w| w.main)
        .map_or_else(|| root.to_path_buf(), |w| w.path);
    let folder = worktree_folder(&main, branch);
    if folder.exists() {
        return Err(tv(
            "m.git.wtExists",
            &[("dir", &folder.display().to_string())],
        ));
    }
    let path = folder.to_string_lossy().into_owned();
    let args: &[&str] = if new {
        &["worktree", "add", "-b", branch, &path]
    } else {
        &["worktree", "add", &path, branch]
    };
    run(root, args)?;
    Ok(folder)
}

/// Quita un árbol (su carpeta); con cambios sin guardar solo si `force`.
pub fn remove_worktree(root: &Path, path: &Path, force: bool) -> Result<(), String> {
    match worktrees(root).iter().find(|w| w.path == path) {
        None => return Err(t("m.git.wtMissing").into()),
        Some(w) if w.main => return Err(t("m.git.wtMain").into()),
        Some(_) => {}
    }
    let path = path.to_string_lossy().into_owned();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&path);
    run(root, &args).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_worktrees() {
        assert!(valid_name("feat/mi-rama"));
        for bad in ["", "-x", "a b", "a..b", "a/", "x.lock"] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        let out = "worktree /r\nHEAD 0123456789\nbranch refs/heads/main\n\nworktree /r.worktrees/x\nHEAD abcdef0123\ndetached\nlocked\n";
        let found = parse_worktrees(out, Path::new("/r.worktrees/x/src"));
        assert!(found[0].main && !found[0].current);
        assert_eq!(found[0].branch.as_deref(), Some("main"));
        assert!(found[1].current && found[1].locked && found[1].branch.is_none());
        assert_eq!(
            worktree_folder(Path::new("/a/repo"), "feat/x"),
            Path::new("/a/repo.worktrees/feat-x")
        );
    }
}
