//! Roles del proyecto (`.tutti/agents`) y los planes que los lanzan en el orden de sus
//! dependencias: un rol empieza cuando terminaron aquellos de los que depende.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::assign::Difficulty;
use crate::functions::tutti;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Role {
    pub name: String,
    pub title: String,
    pub difficulty: String,
    pub depends_on: Vec<String>,
    pub agent: String,
    pub model: String,
    pub specialty: String,
    pub deliverable: String,
    pub description: String,
}

impl Role {
    /// low, medium o high; sin ella, media.
    pub fn level(&self) -> Difficulty {
        match self.difficulty.as_str() {
            "low" => Difficulty::Easy,
            "high" => Difficulty::Hard,
            _ => Difficulty::Medium,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name, "title": self.title, "difficulty": self.difficulty,
            "depends_on": self.depends_on, "agent": self.agent, "model": self.model,
            "specialty": self.specialty, "deliverable": self.deliverable,
            "description": self.description,
        })
    }
}

/// Un rol a partir de su archivo: la cabecera da difficulty, depends-on, agent y model; las tres
/// secciones `##`, por orden, su especialidad, entregable y descripción.
fn parse_role(name: &str, text: &str) -> Role {
    let text = text.replace("\r\n", "\n");
    let (head, body) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .unwrap_or(("", &text));
    let key = |wanted: &str| {
        head.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| *k == wanted)
            .map(|(_, v)| v.trim().to_owned())
            .unwrap_or_default()
    };
    let mut title = None;
    let mut sections: Vec<String> = Vec::new();
    for line in body.lines() {
        if line.starts_with("## ") {
            sections.push(String::new());
        } else if let Some(section) = sections.last_mut() {
            section.push_str(line);
            section.push('\n');
        } else if title.is_none() {
            title = line.strip_prefix("# ").map(|t| t.trim().to_owned());
        }
    }
    let nth = |i: usize| sections.get(i).map_or("", |s| s.trim()).to_owned();
    let mut depends_on: Vec<String> = Vec::new();
    for d in key("depends-on").split(',').map(str::trim) {
        if !d.is_empty() && d != name && !depends_on.iter().any(|x| x == d) {
            depends_on.push(d.to_owned());
        }
    }
    Role {
        name: name.to_owned(),
        title: title
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| name.into()),
        difficulty: key("difficulty"),
        depends_on,
        agent: key("agent"),
        model: key("model"),
        specialty: nth(0),
        deliverable: nth(1),
        description: nth(2),
    }
}

/// Los roles del proyecto, por nombre.
pub fn roles(project: &Path) -> Vec<Role> {
    tutti::list(&tutti::tutti_dir(project).join("agents"))
        .into_iter()
        .filter(|(name, _, is_dir)| !is_dir && name.to_lowercase().ends_with(".md"))
        .map(|(name, path, _)| {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            parse_role(&name[..name.len() - 3], &text)
        })
        .collect()
}

/// El archivo de un rol, para editarlo.
pub fn role_file(project: &Path, name: &str) -> PathBuf {
    tutti::tutti_dir(project)
        .join("agents")
        .join(format!("{name}.md"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Waiting,
    /// Se está abriendo su agente (para no lanzarlo dos veces).
    Launching,
    Running,
    Done,
    Failed,
    Skipped,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Waiting | State::Launching => "espera",
            State::Running => "en curso",
            State::Done => "hecho",
            State::Failed => "falló",
            State::Skipped => "saltado",
        }
    }

    pub fn finished(self) -> bool {
        matches!(self, State::Done | State::Failed | State::Skipped)
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub role: Role,
    pub task: String,
    /// Roles del plan de los que depende.
    pub waits_for: Vec<String>,
    pub state: State,
    pub agent_id: Option<String>,
    pub task_id: Option<u64>,
    pub summary: Option<String>,
    pub files: Vec<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub id: u64,
    pub caller: String,
    pub items: Vec<Item>,
    pub announced: bool,
}

/// Un plan con una tarea por rol; falla si falta un rol, se repite o las dependencias hacen un
/// ciclo.
pub fn build(
    id: u64,
    caller: &str,
    roles: &[Role],
    tasks: &[(String, String)],
) -> Result<Plan, String> {
    let mut items: Vec<Item> = Vec::new();
    for (wanted, task) in tasks {
        let wanted_low = wanted.trim().to_lowercase();
        let Some(role) = roles.iter().find(|r| r.name.to_lowercase() == wanted_low) else {
            let names: Vec<&str> = roles.iter().map(|r| r.name.as_str()).collect();
            return Err(format!(
                "No existe el rol «{wanted}». Roles disponibles: {}.",
                names.join(", ")
            ));
        };
        if items.iter().any(|i| i.role.name == role.name) {
            return Err(format!(
                "El rol «{}» aparece dos veces: cada rol recibe una sola tarea por plan.",
                role.name
            ));
        }
        items.push(Item {
            role: role.clone(),
            task: task.trim().to_owned(),
            waits_for: Vec::new(),
            state: State::Waiting,
            agent_id: None,
            task_id: None,
            summary: None,
            files: Vec::new(),
            note: None,
        });
    }
    let names: HashSet<String> = items.iter().map(|i| i.role.name.clone()).collect();
    for item in &mut items {
        item.waits_for = item.role.depends_on.clone();
        item.waits_for.retain(|d| names.contains(d));
    }
    let plan = Plan {
        id,
        caller: caller.to_owned(),
        items,
        announced: false,
    };
    let order = plan.launch_order();
    if order.len() < plan.items.len() {
        let cycle: Vec<&str> = plan
            .items
            .iter()
            .map(|i| i.role.name.as_str())
            .filter(|n| !order.iter().any(|o| o == n))
            .collect();
        return Err(format!(
            "Las dependencias forman un ciclo entre: {}.",
            cycle.join(", ")
        ));
    }
    Ok(plan)
}

impl Plan {
    /// En qué orden se lanzan; faltan los que están en un ciclo.
    pub fn launch_order(&self) -> Vec<String> {
        let mut order: Vec<String> = Vec::new();
        loop {
            let next: Vec<String> = self
                .items
                .iter()
                .filter(|i| !order.contains(&i.role.name))
                .filter(|i| i.waits_for.iter().all(|d| order.contains(d)))
                .map(|i| i.role.name.clone())
                .collect();
            if next.is_empty() {
                return order;
            }
            order.extend(next);
        }
    }

    fn item(&self, role: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.role.name == role)
    }

    fn state_of(&self, role: &str) -> Option<State> {
        self.item(role).map(|i| i.state)
    }

    /// Los que esperan y ya pueden empezar.
    pub fn ready(&self) -> Vec<usize> {
        (0..self.items.len())
            .filter(|&i| {
                let item = &self.items[i];
                item.state == State::Waiting
                    && item
                        .waits_for
                        .iter()
                        .all(|d| self.state_of(d) == Some(State::Done))
            })
            .collect()
    }

    /// Los que esperan algo que falló o se saltó: no van a poder empezar.
    pub fn blocked_by_failure(&self) -> Vec<usize> {
        (0..self.items.len())
            .filter(|&i| {
                let item = &self.items[i];
                item.state == State::Waiting
                    && item
                        .waits_for
                        .iter()
                        .any(|d| matches!(self.state_of(d), Some(State::Failed | State::Skipped)))
            })
            .collect()
    }

    pub fn finished(&self) -> bool {
        self.items.iter().all(|i| i.state.finished())
    }

    /// Lo que se le manda al agente de un rol: quién es, su tarea y lo que entregaron antes.
    pub fn prompt(&self, index: usize) -> String {
        let item = &self.items[index];
        let r = &item.role;
        let mut lines = vec![format!("[Tutti] Tienes el rol «{}».", r.title)];
        for (label, value) in [
            ("Especialidad", &r.specialty),
            ("Qué debes entregar", &r.deliverable),
            ("Cómo trabajas", &r.description),
        ] {
            if !value.is_empty() {
                lines.push(format!("{label}: {value}"));
            }
        }
        lines.push(format!("\nTu tarea: {}", item.task));
        if !item.waits_for.is_empty() {
            lines.push(
                "\nAntes que tú terminaron estos roles; parte de lo que hicieron:".to_owned(),
            );
            for before in item.waits_for.iter().filter_map(|d| self.item(d)) {
                let summary = before.summary.as_deref().unwrap_or("(sin resumen)");
                let files = if before.files.is_empty() {
                    String::new()
                } else {
                    format!(" — archivos: {}", before.files.join(", "))
                };
                lines.push(format!("- {}: {summary}{files}", before.role.title));
            }
        }
        lines.push("\nAl terminar, llama a report_done con un resumen de lo que hiciste y los archivos que tocaste: otros roles esperan tu resultado.".to_owned());
        lines.join("\n")
    }

    /// El estado del plan para quien lo lanzó.
    pub fn status(&self) -> Value {
        let roles: Vec<Value> = self
            .items
            .iter()
            .map(|i| {
                let waits: Vec<&String> = i
                    .waits_for
                    .iter()
                    .filter(|d| self.state_of(d) != Some(State::Done))
                    .collect();
                let mut role =
                    json!({ "role": i.role.name, "state": i.state.label(), "waits_for": waits });
                for (key, value) in [
                    ("agent_id", &i.agent_id),
                    ("summary", &i.summary),
                    ("note", &i.note),
                ] {
                    if let Some(value) = value {
                        role[key] = value.clone().into();
                    }
                }
                role
            })
            .collect();
        json!({ "plan_id": self.id, "finished": self.finished(), "roles": roles })
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/plan.rs"]
mod tests;
