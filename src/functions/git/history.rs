//! Historial, reparto en carriles del grafo y operaciones sobre un commit.

use std::path::Path;

use super::run;

#[derive(Clone, Debug, Default)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub time: i64,
    pub refs: Vec<String>,
    pub subject: String,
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
    out.lines()
        .filter_map(|line| {
            let mut f = line.splitn(6, '\x1f');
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
    let args =
        arguments(op, &commit.hash, commit.parents.len() > 1).ok_or("Nombre o commit no válido")?;
    let Err(error) = run(root, &args) else {
        return Ok(());
    };
    let conflict = error.to_lowercase().contains("conflict");
    match op {
        // El rebase a medias no se puede resolver desde aquí: se cancela.
        Operation::Rebase if conflict => {
            let _ = run(root, &["rebase", "--abort"]);
            Err(format!(
                "Hay conflictos: se canceló la operación sin tocar nada.\n{error}"
            ))
        }
        // El resto deja el conflicto en los archivos para resolverlo.
        Operation::CherryPick | Operation::Revert | Operation::Merge { .. } if conflict => {
            let files =
                super::run(root, &["diff", "--name-only", "--diff-filter=U"]).unwrap_or_default();
            Err(format!(
                "Hay conflictos en: {}. Resuélvelos desde el apartado Git y haz commit, o cancela la operación allí.",
                files.trim().replace('\n', ", ")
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
mod tests {
    use super::*;

    fn commit(hash: &str, parents: &[&str]) -> Commit {
        Commit {
            hash: hash.into(),
            parents: parents.iter().map(|p| (*p).to_owned()).collect(),
            ..Commit::default()
        }
    }

    #[test]
    fn a_merge_opens_a_second_lane_that_joins_the_first() {
        let (rows, lanes) = layout(&[
            commit("m", &["a", "b"]),
            commit("a", &["base"]),
            commit("b", &["base"]),
            commit("base", &[]),
        ]);
        assert_eq!(lanes, 2);
        assert_eq!(rows[0].parents.len(), 2);
        assert_eq!((rows[1].lane, rows[2].lane), (0, 1));
        // La segunda rama baja al carril donde ya se espera la base.
        assert_eq!(rows[2].parents[0].lane, 0);
        assert!(rows[3].incoming && rows[3].parents.is_empty());
    }

    #[test]
    fn unrelated_tips_do_not_break_the_layout() {
        let (rows, lanes) = layout(&[commit("x", &[]), commit("y", &["z"]), commit("z", &[])]);
        assert_eq!(rows.len(), 3);
        assert_eq!(lanes, 1);
        assert!(!rows[1].incoming && rows[2].incoming);
    }

    #[test]
    fn operations_reject_bad_input() {
        let hash = "0123456789";
        assert!(arguments(&Operation::Tag("-x".into()), hash, false).is_none());
        assert!(arguments(&Operation::Rebase, "--exec=x", false).is_none());
        assert_eq!(
            arguments(&Operation::Revert, hash, true).unwrap(),
            ["revert", "--no-edit", "-m", "1", hash]
        );
        let found = join_summary("M\0a b.rs\0D\0c\0", "3\t1\ta b.rs\0-\t-\tc\0");
        assert_eq!(
            (found[0].added, found[0].deleted, found[1].status),
            (3, 1, 'D')
        );
    }
}
