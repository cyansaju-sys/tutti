//! Git a través del programa `git`: las mismas órdenes que usaba la app anterior.
//! Las que hablan con el remoto pueden tardar: se llaman desde un hilo aparte.

pub mod branches;
pub mod conflicts;
pub mod diff;
pub mod history;

use crate::i18n::{t, tv};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// La salida de git, o su mensaje de error.
pub(crate) fn run_with(root: &Path, args: &[&str], input: Option<&[u8]>) -> Result<String, String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        // Sin preguntas: no hay dónde contestarlas y git se quedaría esperando.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| tv("m.git.noRun", &[("error", &e.to_string())]))?;
    if let (Some(bytes), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(bytes);
    }
    let out = child
        .wait_with_output()
        .map_err(|e| tv("m.git.noRun", &[("error", &e.to_string())]))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        return Ok(stdout);
    }
    let message = format!("{stdout}{}", String::from_utf8_lossy(&out.stderr));
    let message = message.trim();
    Err(if message.is_empty() {
        t("m.git.failed").into()
    } else {
        message.to_owned()
    })
}

pub(crate) fn run(root: &Path, args: &[&str]) -> Result<String, String> {
    run_with(root, args, None)
}

/// Órdenes con una lista de rutas al final (tras «--», para que ninguna parezca una opción).
fn run_paths(root: &Path, args: &[&str], paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut all: Vec<&str> = args.to_vec();
    all.push("--");
    all.extend(paths.iter().map(String::as_str));
    run(root, &all).map(drop)
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// Relativa a la raíz del repositorio.
    pub path: String,
    /// Las dos columnas de `git status`: lo preparado y lo que queda sin preparar.
    pub index: Option<char>,
    pub work: Option<char>,
    /// M, A, U, R, D o C (conflicto).
    pub code: char,
}

impl File {
    pub fn staged(&self) -> bool {
        self.index.is_some_and(|c| c != '?')
    }

    pub fn unstaged(&self) -> bool {
        self.work.is_some() || self.index == Some('?')
    }

    pub fn untracked(&self) -> bool {
        self.index == Some('?')
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Raíz del repositorio (puede estar por encima del proyecto abierto).
    pub top: PathBuf,
    pub branch: String,
    pub ahead: usize,
    pub behind: usize,
    pub has_upstream: bool,
    pub has_remote: bool,
    pub files: Vec<File>,
    /// Rutas que git ignora (las carpetas, enteras).
    pub ignored: Vec<PathBuf>,
}

/// Código corto a partir de las dos columnas de `git status --porcelain`.
fn status_code(xy: &str) -> char {
    if xy == "??" {
        return 'U';
    }
    if xy.contains('U') || xy == "AA" || xy == "DD" {
        return 'C';
    }
    match xy.chars().find(|c| *c != ' ') {
        Some('R' | 'C') => 'R',
        Some(c) => c,
        None => 'M',
    }
}

fn parse_status(out: &str) -> Vec<File> {
    let mut parts = out.split('\0').filter(|p| p.len() > 3);
    let mut files = Vec::new();
    while let Some(entry) = parts.next() {
        let (Some(xy), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        let mut columns = xy.chars().map(|c| (c != ' ').then_some(c));
        let index = columns.next().flatten();
        let work = columns.next().flatten();
        if matches!(index, Some('R' | 'C')) {
            parts.next(); // el nombre anterior viene aparte
        }
        files.push(File {
            path: path.to_owned(),
            index,
            work,
            code: status_code(xy),
        });
    }
    files
}

/// `None` si la carpeta no es un repositorio.
pub fn status(root: &Path) -> Option<Status> {
    let top = PathBuf::from(
        run(root, &["rev-parse", "--show-toplevel"])
            .ok()?
            .trim_end_matches('\n'),
    );
    // `symbolic-ref` también funciona sin ningún commit; con HEAD suelto falla.
    let branch = run(&top, &["symbolic-ref", "--short", "-q", "HEAD"])
        .or_else(|_| run(&top, &["rev-parse", "--abbrev-ref", "HEAD"]))
        .ok()?
        .trim()
        .to_owned();
    // Sin bloquear el índice: la terminal puede estar usando git a la vez.
    let files = parse_status(
        &run(
            &top,
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v1",
                "-z",
                "-uall",
            ],
        )
        .unwrap_or_default(),
    );
    let counts = run(
        &top,
        &["rev-list", "--left-right", "--count", "@{u}...HEAD"],
    );
    let mut numbers = counts
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .map(|n| n.parse().unwrap_or(0));
    let behind = numbers.next().unwrap_or(0);
    let ahead = numbers.next().unwrap_or(0);
    let ignored = run(
        &top,
        &[
            "ls-files",
            "-o",
            "-i",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
    )
    .unwrap_or_default()
    .split('\0')
    .filter(|p| !p.is_empty())
    .map(|p| top.join(p.trim_end_matches('/')))
    .collect();
    Some(Status {
        has_remote: run(&top, &["remote"]).is_ok_and(|r| !r.trim().is_empty()),
        has_upstream: counts.is_ok(),
        top,
        branch,
        ahead,
        behind,
        files,
        ignored,
    })
}

pub fn stage(root: &Path, paths: &[String]) -> Result<(), String> {
    run_paths(root, &["add"], paths)
}

pub fn unstage(root: &Path, paths: &[String]) -> Result<(), String> {
    // Sin ningún commit no hay a qué restaurar: se saca del índice.
    if run(root, &["rev-parse", "-q", "--verify", "HEAD"]).is_err() {
        return run_paths(root, &["rm", "--cached", "-r", "-q"], paths);
    }
    run_paths(root, &["restore", "--staged"], paths)
}

/// Deshace los cambios sin preparar; los archivos nuevos van a la papelera.
pub fn discard(root: &Path, tracked: &[String], fresh: &[String]) -> Result<(), String> {
    run_paths(root, &["restore", "--worktree"], tracked)?;
    for path in fresh {
        trash::delete(root.join(path)).map_err(|e| {
            tv(
                "m.git.noTrash",
                &[("path", path), ("error", &e.to_string())],
            )
        })?;
    }
    Ok(())
}

pub fn commit(root: &Path, message: &str, amend: bool) -> Result<(), String> {
    let message = message.trim();
    if amend {
        // Sin mensaje nuevo conserva el que tenía.
        let args: &[&str] = if message.is_empty() {
            &["commit", "--amend", "--no-edit"]
        } else {
            &["commit", "--amend", "-m", message]
        };
        return run(root, args).map(drop);
    }
    // Sin nada preparado se prepara todo, como hacía la app.
    if run(root, &["diff", "--cached", "--name-only"])?
        .trim()
        .is_empty()
    {
        run(root, &["add", "-A"])?;
    }
    run(root, &["commit", "-m", message]).map(drop)
}

/// Cancela la operación con conflictos que haya a medias.
pub fn abort_operation(root: &Path) -> Result<(), String> {
    let has = |name: &str| run(root, &["rev-parse", "-q", "--verify", name]).is_ok();
    let args = if has("MERGE_HEAD") {
        ["merge", "--abort"]
    } else if has("CHERRY_PICK_HEAD") {
        ["cherry-pick", "--abort"]
    } else if has("REVERT_HEAD") {
        ["revert", "--abort"]
    } else {
        ["reset", "--merge"] // un merge --squash no deja MERGE_HEAD
    };
    run(root, &args).map(drop)
}

/// Trae lo nuevo del remoto sin tocar nada local.
pub fn fetch(root: &Path) -> Result<(), String> {
    run(root, &["fetch", "--quiet"]).map(drop)
}

/// Solo avance simple: si las ramas divergieron, avisa en vez de unir a ciegas.
pub fn pull(root: &Path) -> Result<(), String> {
    run(root, &["pull", "--ff-only"]).map(drop)
}

pub fn push(root: &Path) -> Result<(), String> {
    let args: &[&str] = if run(root, &["rev-parse", "--abbrev-ref", "@{u}"]).is_ok() {
        &["push"]
    } else {
        &["push", "-u", "origin", "HEAD"]
    };
    run(root, args).map(drop)
}

/// Contenido de un archivo en «HEAD», en un commit o en lo preparado (`""`); `None` si no está ahí.
pub fn show(root: &Path, revision: &str, path: &str) -> Option<String> {
    run(root, &["show", &format!("{revision}:{path}")]).ok()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Added,
    Modified,
    Deleted,
}

/// Líneas (desde 1) que cambian respecto a HEAD, según las cabeceras de `diff -U0`.
fn parse_marks(diff: &str) -> BTreeMap<usize, Mark> {
    let mut out = BTreeMap::new();
    for line in diff.lines() {
        let Some(rest) = line.strip_prefix("@@ -") else {
            continue;
        };
        let mut ranges = rest.split_whitespace();
        let (Some(old), Some(new)) = (ranges.next(), ranges.next()) else {
            continue;
        };
        let count = |r: &str| r.split_once(',').map_or(Some(1), |(_, n)| n.parse().ok());
        let new = new.trim_start_matches('+');
        let start = new.split(',').next().and_then(|n| n.parse::<usize>().ok());
        let (Some(removed), Some(added), Some(start)) = (count(old), count(new), start) else {
            continue;
        };
        if added == 0 {
            out.insert(start.max(1), Mark::Deleted);
        }
        for i in 0..added {
            let mark = if removed > 0 {
                Mark::Modified
            } else {
                Mark::Added
            };
            out.insert(start + i, mark);
        }
    }
    out
}

/// Quién cambió una línea.
#[derive(Clone, Debug, Default)]
pub struct Author {
    pub name: String,
    /// Segundos desde 1970.
    pub time: i64,
    pub summary: String,
    pub mine: bool,
    pub uncommitted: bool,
}

/// El commit de cada línea de un archivo.
#[derive(Clone, Debug, Default)]
pub struct Blame {
    lines: Vec<String>,
    commits: std::collections::HashMap<String, Author>,
}

impl Blame {
    /// `line` empieza en 0.
    pub fn line(&self, line: usize) -> Option<&Author> {
        self.commits.get(self.lines.get(line)?)
    }
}

fn parse_blame(out: &str, me: &str) -> Blame {
    let mut blame = Blame::default();
    let mut current = String::new();
    for line in out.lines() {
        let mut words = line.split(' ');
        let first = words.next().unwrap_or_default();
        if first.len() == 40 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
            current = first.to_owned();
            blame.lines.push(current.clone());
            blame
                .commits
                .entry(current.clone())
                .or_insert_with(|| Author {
                    uncommitted: current.bytes().all(|b| b == b'0'),
                    ..Author::default()
                });
            continue;
        }
        let Some(commit) = blame.commits.get_mut(&current) else {
            continue;
        };
        if let Some(v) = line.strip_prefix("author ") {
            commit.name = v.to_owned();
        } else if let Some(v) = line.strip_prefix("author-mail ") {
            commit.mine = !me.is_empty() && v.trim_matches(['<', '>']).eq_ignore_ascii_case(me);
        } else if let Some(v) = line.strip_prefix("author-time ") {
            commit.time = v.parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("summary ") {
            commit.summary = v.to_owned();
        }
    }
    blame
}

/// Marcas y autores de un archivo que git sigue; vacío para el resto.
pub fn file_info(file: &Path) -> (BTreeMap<usize, Mark>, Option<Blame>) {
    let empty = (BTreeMap::new(), None);
    let (Some(folder), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str()))
    else {
        return empty;
    };
    if run(folder, &["ls-files", "--error-unmatch", "--", name]).is_err() {
        return empty;
    }
    let diff = run(folder, &["diff", "-U0", "HEAD", "--", name]).unwrap_or_default();
    let me = run(folder, &["config", "user.email"]).unwrap_or_default();
    let blame = run(folder, &["blame", "--porcelain", "--", name])
        .ok()
        .map(|out| parse_blame(&out, me.trim()));
    (parse_marks(&diff), blame)
}

/// «hace 3 h», como la app anterior.
pub fn ago(time: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let minutes = ((now - time) / 60).max(1);
    match minutes {
        m if m < 60 => tv("gg.minAgo", &[("n", &m.to_string())]),
        m if m < 60 * 24 => tv("gg.hAgo", &[("n", &(m / 60).to_string())]),
        m if m < 60 * 24 * 30 => tv("gg.dAgo", &[("n", &(m / 60 / 24).to_string())]),
        m if m < 60 * 24 * 365 => tv("time.monthsAgo", &[("n", &(m / 60 / 24 / 30).to_string())]),
        m => tv("time.yearsAgo", &[("n", &(m / 60 / 24 / 365).to_string())]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reads_columns_and_renames() {
        let files = parse_status("M  a.rs\0 M b.rs\0?? c d.rs\0R  new.rs\0old.rs\0UU e.rs\0");
        let codes: String = files.iter().map(|f| f.code).collect();
        assert_eq!(codes, "MMURC");
        assert!(files[0].staged() && !files[0].unstaged());
        assert!(!files[1].staged() && files[1].unstaged());
        assert!(files[2].untracked() && !files[2].staged());
        assert_eq!(files[3].path, "new.rs");
    }

    /// De principio a fin contra un repositorio de verdad.
    #[test]
    fn works_against_a_real_repository() {
        let root = std::env::temp_dir().join(format!("tutti-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let git = |args: &[&str]| run(&root, args).unwrap();
        let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "prueba@ejemplo.test"]);
        git(&["config", "user.name", "Prueba"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["config", "core.hooksPath", ".sin-hooks"]);

        // Sin ningún commit: preparar y quitar de lo preparado.
        write("a.txt", "uno\ndos\n");
        let paths = vec!["a.txt".to_owned()];
        stage(&root, &paths).unwrap();
        unstage(&root, &paths).unwrap();
        assert!(status(&root).unwrap().files[0].untracked());
        commit(&root, "primero", false).unwrap();
        let s = status(&root).unwrap();
        assert_eq!((s.branch.as_str(), s.files.len()), ("main", 0));
        assert!(!s.has_remote && !s.has_upstream);

        // Un cambio: marcas, autores, contenido anterior y descartar.
        write("a.txt", "uno\nDOS\n");
        let (marks, blame) = file_info(&root.join("a.txt"));
        assert_eq!(marks[&2], Mark::Modified);
        let blame = blame.unwrap();
        assert!(blame.line(0).unwrap().mine && blame.line(1).unwrap().uncommitted);
        assert_eq!(show(&root, "HEAD", "a.txt").unwrap(), "uno\ndos\n");
        discard(&root, &paths, &[]).unwrap();
        assert!(status(&root).unwrap().files.is_empty());

        // Dos ramas que tocan la misma línea: conflicto, cancelar y resolver.
        branches::create(&root, "otra", None).unwrap();
        write("a.txt", "uno\nde otra\n");
        commit(&root, "en otra", false).unwrap();
        branches::checkout(&root, "main", false).unwrap();
        write("a.txt", "uno\nde main\n");
        commit(&root, "en main", false).unwrap();
        let commits = history::log(&root);
        assert_eq!(commits.len(), 3);
        let other = commits.iter().find(|c| c.subject == "en otra").unwrap();
        assert_eq!(history::changed(&root, other)[0].path, "a.txt");
        let merge = history::Operation::Merge {
            no_ff: false,
            squash: false,
            no_commit: false,
        };
        assert!(history::operate(&root, &merge, other).is_err());
        assert_eq!(status(&root).unwrap().files[0].code, 'C');
        let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
        let found = conflicts::find(&text);
        let resolved = conflicts::resolve(&text, &found[0], conflicts::Choice::Incoming);
        assert_eq!(resolved, "uno\nde otra\n");
        abort_operation(&root).unwrap();
        assert!(status(&root).unwrap().files.is_empty());

        let names: Vec<String> = branches::list(&root)
            .unwrap()
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert!(names.contains(&"main".to_owned()) && names.contains(&"otra".to_owned()));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn marks_from_hunk_headers() {
        let marks = parse_marks("@@ -1 +1 @@\n@@ -4,0 +5,2 @@ fn x\n@@ -9,2 +10,0 @@\n");
        assert_eq!(marks[&1], Mark::Modified);
        assert_eq!((marks[&5], marks[&6]), (Mark::Added, Mark::Added));
        assert_eq!(marks[&10], Mark::Deleted);
    }
}
