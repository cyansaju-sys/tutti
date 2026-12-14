//! Historial, reparto en carriles del grafo y operaciones sobre un commit.

use crate::i18n::{t, tv};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use super::run;

#[derive(Clone, Debug, Default)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub time: i64,
    pub refs: Vec<String>,
    pub subject: String,
    /// Fecha y hora locales ya formateadas; vacía si no se pidió.
    pub date: String,
}

impl Commit {
    pub fn short(&self) -> &str {
        self.hash.get(..7).unwrap_or(&self.hash)
    }

    pub fn is_head(&self) -> bool {
        self.refs
            .iter()
            .any(|r| r == "HEAD" || r.starts_with("HEAD -> "))
    }
}

pub const LIMIT: usize = 400;

/// Historial de todas las ramas, de lo más nuevo a lo más viejo.
pub fn log(root: &Path) -> Vec<Commit> {
    let limit = format!("-n{LIMIT}");
    let out = run(
        root,
        &[
            "log",
            "--all",
            "--date-order",
            &limit,
            "--format=%H%x1f%P%x1f%an%x1f%at%x1f%D%x1f%s",
        ],
    )
    .unwrap_or_default();
    parse(&out)
}

/// Commits que tocaron un archivo (ruta relativa a la raíz), de lo más nuevo a lo más viejo.
pub fn file_log(root: &Path, path: &str) -> Vec<Commit> {
    let limit = format!("-n{LIMIT}");
    let out = run(
        root,
        &[
            "log",
            &limit,
            "--date=format-local:%-d/%-m/%Y, %H:%M:%S",
            "--format=%H%x1f%P%x1f%an%x1f%at%x1f%D%x1f%s%x1f%ad",
            "--",
            path,
        ],
    )
    .unwrap_or_default();
    parse(&out)
}

fn parse(out: &str) -> Vec<Commit> {
    out.lines()
        .filter_map(|line| {
            let mut f = line.splitn(7, '\x1f');
            Some(Commit {
                hash: f.next()?.to_owned(),
                parents: f.next()?.split_whitespace().map(str::to_owned).collect(),
                author: f.next()?.to_owned(),
                time: f.next()?.parse().unwrap_or(0),
                refs: f
                    .next()?
                    .split(", ")
                    .filter(|r| !r.is_empty())
                    .map(str::to_owned)
                    .collect(),
                subject: f.next()?.to_owned(),
                date: f.next().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct Changed {
    pub status: char,
    pub path: String,
    pub added: usize,
    pub deleted: usize,
}

const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// Archivos que cambió un commit respecto a su primer padre.
pub fn changed(root: &Path, commit: &Commit) -> Vec<Changed> {
    let from = commit.parents.first().map_or(EMPTY_TREE, String::as_str);
    // Sin detectar renombrados: cada ruta sale entera y las dos listas casan.
    let args = |kind| ["diff", kind, "--no-renames", "-z", from, &commit.hash];
    let names = run(root, &args("--name-status")).unwrap_or_default();
    let counts = run(root, &args("--numstat")).unwrap_or_default();
    join_summary(&names, &counts)
}

/// Une `--name-status -z` y `--numstat -z`.
fn join_summary(names: &str, counts: &str) -> Vec<Changed> {
    let numbers: std::collections::HashMap<&str, (usize, usize)> = counts
        .split('\0')
        .filter_map(|line| {
            let mut f = line.splitn(3, '\t');
            let added = f.next()?.parse().unwrap_or(0); // binarios: «-»
            let deleted = f.next()?.parse().unwrap_or(0);
            Some((f.next()?, (added, deleted)))
        })
        .collect();
    let mut parts = names.split('\0');
    let mut out = Vec::new();
    while let (Some(status), Some(path)) = (parts.next(), parts.next()) {
        let (added, deleted) = numbers.get(path).copied().unwrap_or_default();
        out.push(Changed {
            status: status.chars().next().unwrap_or('M'),
            path: path.to_owned(),
            added,
            deleted,
        });
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    Tag(String),
    Branch(String),
    Checkout,
    CherryPick,
    Revert,
    Merge {
        no_ff: bool,
        squash: bool,
        no_commit: bool,
    },
    Rebase,
    ResetSoft,
    ResetMixed,
    ResetHard,
}

/// Argumentos de git; `None` si el hash o el nombre no valen.
fn arguments<'a>(op: &'a Operation, hash: &'a str, is_merge: bool) -> Option<Vec<&'a str>> {
    if hash.len() < 7 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // En un merge hay que decir con qué padre se compara.
    let with_parent = |command: &[&'a str]| {
        let mut args = command.to_vec();
        if is_merge {
            args.extend(["-m", "1"]);
        }
        args.push(hash);
        args
    };
    Some(match op {
        Operation::Tag(name) if super::branches::valid_name(name) => vec!["tag", name, hash],
        Operation::Branch(name) if super::branches::valid_name(name) => vec!["branch", name, hash],
        Operation::Tag(_) | Operation::Branch(_) => return None,
        Operation::Checkout => vec!["switch", "--detach", hash],
        Operation::CherryPick => with_parent(&["cherry-pick"]),
        Operation::Revert => with_parent(&["revert", "--no-edit"]),
        // Squash junta todo en el índice y nunca hace commit solo.
        Operation::Merge { squash: true, .. } => vec!["merge", "--squash", hash],
        Operation::Merge {
            no_ff, no_commit, ..
        } => {
            let mut args = vec!["merge"];
            if *no_ff {
                args.push("--no-ff");
            }
            args.push(if *no_commit {
                "--no-commit"
            } else {
                "--no-edit"
            });
            args.push(hash);
            args
        }
        Operation::Rebase => vec!["rebase", hash],
        Operation::ResetSoft => vec!["reset", "--soft", hash],
        Operation::ResetMixed => vec!["reset", "--mixed", hash],
        Operation::ResetHard => vec!["reset", "--hard", hash],
    })
}

pub fn operate(root: &Path, op: &Operation, commit: &Commit) -> Result<(), String> {
    let args = arguments(op, &commit.hash, commit.parents.len() > 1).ok_or(t("m.git.badName"))?;
    let Err(error) = run(root, &args) else {
        return Ok(());
    };
    let conflict = error.to_lowercase().contains("conflict");
    match op {
        // El rebase a medias no se puede resolver desde aquí: se cancela.
        Operation::Rebase if conflict => {
            let _ = run(root, &["rebase", "--abort"]);
            Err(tv("m.git.conflicts", &[("detail", &error)]))
        }
        // El resto deja el conflicto en los archivos para resolverlo.
        Operation::CherryPick | Operation::Revert | Operation::Merge { .. } if conflict => {
            let files =
                super::run(root, &["diff", "--name-only", "--diff-filter=U"]).unwrap_or_default();
            Err(tv(
                "m.git.conflictsOpen",
                &[("files", &files.trim().replace('\n', ", "))],
            ))
        }
        _ => Err(error),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub lane: usize,
    pub color: usize,
}

/// Lo que hay que dibujar en la fila de un commit.
#[derive(Clone, Debug)]
pub struct Row {
    pub lane: usize,
    pub color: usize,
    /// Llega una línea desde arriba al propio commit.
    pub incoming: bool,
    /// Carriles que cruzan la fila sin tocar el commit.
    pub through: Vec<Edge>,
    /// Otras ramas que terminan aquí.
    pub merges: Vec<Edge>,
    /// Carriles hacia sus padres.
    pub parents: Vec<Edge>,
}

/// Pone en un carril el commit que se espera ver; sin color, estrena uno.
fn claim<'a>(
    active: &mut Vec<Option<&'a str>>,
    colors: &mut Vec<usize>,
    next_color: &mut usize,
    lane: usize,
    hash: &'a str,
    color: Option<usize>,
) {
    if lane == active.len() {
        active.push(None);
        colors.push(0);
    }
    active[lane] = Some(hash);
    colors[lane] = color.unwrap_or_else(|| {
        *next_color += 1;
        *next_color - 1
    });
}

/// Reparte los commits (de más nuevo a más viejo) en carriles; devuelve las filas y cuántos hay.
pub fn layout(commits: &[Commit]) -> (Vec<Row>, usize) {
    // Por carril: el commit que se espera ver ahí.
    let mut active: Vec<Option<&str>> = Vec::new();
    let mut colors: Vec<usize> = Vec::new();
    let mut next_color = 0;
    let mut lanes = 1;
    let mut rows = Vec::new();

    for commit in commits {
        let hash = commit.hash.as_str();
        let waiting: Vec<usize> = (0..active.len())
            .filter(|&i| active[i] == Some(hash))
            .collect();
        let free = |active: &[Option<&str>]| {
            active
                .iter()
                .position(Option::is_none)
                .unwrap_or(active.len())
        };
        let lane = waiting.first().copied().unwrap_or_else(|| free(&active));
        if waiting.is_empty() {
            claim(&mut active, &mut colors, &mut next_color, lane, hash, None);
        }
        let color = colors[lane];
        let merges: Vec<Edge> = waiting
            .iter()
            .skip(1)
            .map(|&i| Edge {
                lane: i,
                color: colors[i],
            })
            .collect();
        let through: Vec<Edge> = (0..active.len())
            .filter(|&i| active[i].is_some_and(|h| h != hash))
            .map(|i| Edge {
                lane: i,
                color: colors[i],
            })
            .collect();
        // Este commit ya llegó: se liberan los carriles que lo esperaban.
        for &i in &waiting {
            active[i] = None;
        }
        if waiting.is_empty() {
            active[lane] = None;
        }

        let mut parents = Vec::new();
        for (n, parent) in commit.parents.iter().enumerate() {
            if let Some(i) = active.iter().position(|h| *h == Some(parent.as_str())) {
                parents.push(Edge {
                    lane: i,
                    color: colors[i],
                });
                continue;
            }
            // El primer padre sigue en su carril; los demás abren uno.
            let target = if n == 0 { lane } else { free(&active) };
            claim(
                &mut active,
                &mut colors,
                &mut next_color,
                target,
                parent,
                (n == 0).then_some(color),
            );
            parents.push(Edge {
                lane: target,
                color: colors[target],
            });
        }
        while active.last() == Some(&None) {
            active.pop();
            colors.pop();
        }
        let used = parents
            .iter()
            .chain(&merges)
            .chain(&through)
            .map(|e| e.lane + 1);
        lanes = used
            .chain([lanes, active.len(), lane + 1])
            .max()
            .unwrap_or(1);
        rows.push(Row {
            lane,
            color,
            incoming: !waiting.is_empty(),
            through,
            merges,
            parents,
        });
    }
    (rows, lanes)
}

#[cfg(test)]
#[path = "../../../tests/functions/git/history.rs"]
mod tests;

/// Lo que lee el hilo: los commits, sus filas y cuántos carriles hay.
type Read = (Vec<Commit>, Vec<Row>, usize);

/// El historial con su reparto en carriles, leído en segundo plano: el hilo de la interfaz nunca
/// espera a `git log`, ni al abrir un proyecto ni cuando algo cambia.
#[derive(Default)]
pub struct Log {
    pub commits: Vec<Commit>,
    pub rows: Vec<Row>,
    pub lanes: usize,
    root: Option<PathBuf>,
    /// La generación de git con la que se leyó lo que hay.
    generation: Option<u64>,
    reading: Option<(u64, Receiver<Read>)>,
}

impl Log {
    /// Recoge lo que acabó y, si el repositorio cambió, lo vuelve a leer. `wake` avisa al acabar.
    pub fn refresh(&mut self, root: &Path, generation: u64, wake: impl Fn() + Send + 'static) {
        if self.root.as_deref() != Some(root) {
            // Otro proyecto: lo del anterior no vale ni se muestra mientras llega lo nuevo.
            *self = Self {
                root: Some(root.to_path_buf()),
                ..Self::default()
            };
        }
        if let Some((read, receiver)) = &self.reading
            && let Ok((commits, rows, lanes)) = receiver.try_recv()
        {
            self.generation = Some(*read);
            (self.commits, self.rows, self.lanes) = (commits, rows, lanes);
            self.reading = None;
        }
        if self.reading.is_none() && self.generation != Some(generation) {
            let (send, receive) = channel();
            let root = root.to_path_buf();
            std::thread::spawn(move || {
                let commits = log(&root);
                let (rows, lanes) = layout(&commits);
                let _ = send.send((commits, rows, lanes));
                wake();
            });
            self.reading = Some((generation, receive));
        }
    }
}
