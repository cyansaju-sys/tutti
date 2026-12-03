//! El roadmap del proyecto: el plan por fases, un nivel por encima de las specs. Es Markdown normal:
//! cada «##» es una fase y cada elemento de lista de primer nivel un ítem; el `nombre` del principio lo
//! vincula a una spec. El estado de cada ítem sale de su casilla y de `specs/`.

use std::path::{Path, PathBuf};

use super::{task_progress, tutti_dir};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Done,
    /// Tiene su spec y le quedan tareas.
    Active,
    /// Sin spec todavía.
    Pending,
    /// Sin casilla ni spec: solo lo sabe quien mire el código.
    Unknown,
}

pub struct Item {
    pub text: String,
    pub change: Option<String>,
    pub line: usize,
    /// Carpeta de su spec, si existe.
    pub dir: Option<PathBuf>,
    pub done: usize,
    pub total: usize,
    pub status: Status,
}

pub struct Phase {
    pub title: String,
    pub items: Vec<Item>,
}

impl Phase {
    /// Hechos y total (lo que no se sabe cuenta como no hecho).
    pub fn progress(&self) -> (usize, usize) {
        let done = self.items.iter().filter(|i| i.status == Status::Done);
        (done.count(), self.items.len())
    }
}

pub struct Roadmap {
    pub file: PathBuf,
    /// Ruta relativa al proyecto.
    pub rel: String,
    pub exists: bool,
    pub phases: Vec<Phase>,
    /// La primera fase con algo sin terminar.
    pub current: Option<usize>,
    /// (fase, ítem) de lo siguiente.
    pub next: Option<(usize, usize)>,
}

fn safe(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

/// El texto de un elemento de lista de primer nivel (las sublistas son detalle del ítem).
fn list_item(line: &str) -> Option<&str> {
    let line = line.strip_prefix(' ').unwrap_or(line);
    let rest = if let Some(rest) = line.strip_prefix(['-', '*', '+']) {
        rest
    } else {
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        line[digits..].strip_prefix(['.', ')'])?
    };
    rest.starts_with(char::is_whitespace)
        .then(|| rest.trim_start())
}

/// `[ ] texto` → (marcada, texto).
fn checkbox(body: &str) -> (Option<bool>, &str) {
    for (mark, checked) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
        if let Some(rest) = body.strip_prefix(mark)
            && rest.starts_with(char::is_whitespace)
        {
            return (Some(checked), rest.trim_start());
        }
    }
    (None, body)
}

/// Lo que va entre comillas invertidas y puede ser el nombre de una spec.
fn mentions(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2).filter(|m| safe(m))
}

struct RawItem {
    text: String,
    checked: Option<bool>,
    change: Option<String>,
    mentions: Vec<String>,
    line: usize,
}

fn parse(text: &str) -> Vec<(String, Vec<RawItem>)> {
    let mut phases: Vec<(String, Vec<RawItem>)> = Vec::new();
    let mut fence = false;
    for (i, raw) in text.lines().enumerate() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if let Some(head) = raw.strip_prefix("##")
            && head.starts_with(char::is_whitespace)
        {
            let title = head.trim().trim_end_matches('#').trim_end();
            if !title.is_empty() {
                phases.push((title.to_owned(), Vec::new()));
                continue;
            }
        }
        let (Some(body), Some(phase)) = (list_item(raw), phases.last_mut()) else {
            continue;
        };
        let (checked, mut body) = checkbox(body);
        let mut change = None;
        if let Some((name, rest)) = body.strip_prefix('`').and_then(|b| b.split_once('`'))
            && safe(name)
        {
            change = Some(name.to_owned());
            let rest = rest.trim_start();
            body = rest
                .strip_prefix(['—', '–', ':', '-'])
                .unwrap_or(rest)
                .trim_start();
        }
        let text = body.trim();
        phase.1.push(RawItem {
            text: if text.is_empty() {
                change.clone().unwrap_or_default()
            } else {
                text.to_owned()
            },
            checked,
            mentions: mentions(body).map(str::to_owned).collect(),
            change,
            line: i + 1,
        });
    }
    phases
}

/// El de `.tutti` y, si no, el que ya tenga el proyecto en la raíz.
pub fn file(project: &Path) -> PathBuf {
    let own = tutti_dir(project).join("roadmap.md");
    [
        own.clone(),
        project.join("ROADMAP.md"),
        project.join("roadmap.md"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .unwrap_or(own)
}

pub fn state(project: &Path) -> Roadmap {
    let file = file(project);
    let text = std::fs::read_to_string(&file).ok();
    let specs = tutti_dir(project).join("specs");
    let exists_spec = |name: &str| name != "." && name != ".." && specs.join(name).is_dir();
    let phases: Vec<Phase> = parse(text.as_deref().unwrap_or_default())
        .into_iter()
        .map(|(title, items)| Phase {
            title,
            items: items
                .into_iter()
                .map(|raw| {
                    // El nombre del principio manda; si no, cualquier `nombre` que sea una spec de verdad.
                    let change = raw
                        .change
                        .or_else(|| raw.mentions.into_iter().find(|m| exists_spec(m)));
                    let dir = change
                        .as_deref()
                        .filter(|c| exists_spec(c))
                        .map(|c| specs.join(c));
                    let (done, total) = dir
                        .as_ref()
                        .and_then(|d| task_progress(&d.join("tasks.md")))
                        .unwrap_or_default();
                    let checked = raw.checked == Some(true);
                    let status = if dir.is_some() {
                        if checked || (total > 0 && done == total) {
                            Status::Done
                        } else {
                            Status::Active
                        }
                    } else if checked {
                        Status::Done
                    } else if raw.checked.is_some() || change.is_some() {
                        Status::Pending
                    } else {
                        Status::Unknown
                    };
                    Item {
                        text: raw.text,
                        change,
                        line: raw.line,
                        dir,
                        done,
                        total,
                        status,
                    }
                })
                .collect(),
        })
        .collect();
    let current = phases
        .iter()
        .position(|p| p.items.iter().any(|i| i.status != Status::Done));
    let next = current.and_then(|from| {
        phases
            .iter()
            .enumerate()
            .skip(from)
            .find_map(|(pi, p)| {
                let ii = p.items.iter().position(|i| i.status == Status::Active)?;
                Some((pi, ii))
            })
            .or_else(|| {
                let ii = phases[from]
                    .items
                    .iter()
                    .position(|i| i.status != Status::Done)?;
                Some((from, ii))
            })
    });
    let rel = file
        .strip_prefix(project)
        .unwrap_or(&file)
        .to_string_lossy()
        .replace('\\', "/");
    Roadmap {
        file,
        rel,
        exists: text.is_some(),
        phases,
        current,
        next,
    }
}

const TEMPLATE: &str = "# Roadmap\n\nUna fase por «##»; cada ítem es una spec. Empiézalo con su `nombre-del-cambio` (la carpeta en .tutti/specs) para vincularlo.\n\n## Fase 1 — Base\n\n- [ ] `primer-cambio` — qué entrega\n- [ ] `segundo-cambio` — qué entrega\n\n## Fase 2 — \n\n- [ ] \n";

/// Crea `roadmap.md` en la carpeta de Tutti con la plantilla; devuelve el archivo.
pub fn create(project: &Path) -> Result<PathBuf, String> {
    let file = super::ensure_dir(project, "")?.join("roadmap.md");
    if file.exists() {
        return Err("Ya existe".to_owned());
    }
    std::fs::write(&file, TEMPLATE).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_take_their_status_from_checkbox_and_spec() {
        let project = std::env::temp_dir().join(format!("tutti-rm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&project);
        let spec = project.join(".tutti/specs/pagos");
        std::fs::create_dir_all(&spec).unwrap();
        std::fs::write(spec.join("tasks.md"), "- [x] a\n- [ ] b\n").unwrap();
        std::fs::write(
            project.join(".tutti/roadmap.md"),
            "# R\n## Fase 1 ##\n- [x] `init` — base\n  - sublista\n## Fase 2\n- [ ] Cobros con `pagos`\n- Algo suelto\n```\n- no cuenta\n```\n1. [ ] `luego`: después\n",
        )
        .unwrap();
        let r = state(&project);
        let titles: Vec<_> = r.phases.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["Fase 1", "Fase 2"]);
        let status: Vec<_> = r.phases[1].items.iter().map(|i| i.status).collect();
        assert_eq!(status, [Status::Active, Status::Unknown, Status::Pending]);
        assert_eq!(
            (r.phases[1].items[0].done, r.phases[1].items[0].total),
            (1, 2)
        );
        assert_eq!(r.phases[1].items[2].text, "después");
        assert_eq!((r.current, r.next), (Some(1), Some((1, 0))));
        assert_eq!(r.rel, ".tutti/roadmap.md");
        let _ = std::fs::remove_dir_all(project);
    }
}
