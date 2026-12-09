//! Reparto según la capacidad: el nivel de cada modelo, qué agente conviene a una dificultad y el
//! historial de aciertos (`agent_history` en los ajustes).

use serde_json::{Map, Value, json};

use crate::functions::system::storage;
use crate::i18n::tv;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tier {
    Basic,
    Standard,
    Advanced,
}

impl Tier {
    pub fn id(self) -> &'static str {
        match self {
            Tier::Basic => "basic",
            Tier::Standard => "standard",
            Tier::Advanced => "advanced",
        }
    }
}

/// La dificultad pide como mínimo el nivel del mismo orden.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    pub fn id(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Medium => "medium",
            Difficulty::Hard => "hard",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.id() == id)
    }

    pub fn required(self) -> Tier {
        match self {
            Difficulty::Easy => Tier::Basic,
            Difficulty::Medium => Tier::Standard,
            Difficulty::Hard => Tier::Advanced,
        }
    }
}

// Palabras que delatan un modelo pequeño o rápido, o uno grande y capaz (en minúsculas).
const BASIC: [&str; 8] = [
    "haiku", "flash", "lite", "small", "nano", "tiny", "instant", "8b",
];
const ADVANCED: [&str; 12] = [
    "opus", "fable", "ultra", "max", "pro", "large", "reasoner", "o1", "o3", "o4", "gpt-5",
    "gpt-4.5",
];
const STANDARD: [&str; 6] = ["sonnet", "gpt-4", "gemini", "codestral", "medium", "plus"];

/// Nivel del modelo y si se reconoció (si no, se asume intermedio).
pub fn tier(model: Option<&str>) -> (Tier, bool) {
    let m = model.unwrap_or_default().to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    // «mini» suelto: no es el de «gemini».
    let mini = m
        .match_indices("mini")
        .any(|(i, _)| !m[..i].ends_with(|c: char| c.is_ascii_lowercase()));
    if m.is_empty() {
        (Tier::Standard, false)
    } else if has(&BASIC) || m.contains("7b") || mini {
        (Tier::Basic, true)
    } else if has(&ADVANCED) {
        (Tier::Advanced, true)
    } else {
        (Tier::Standard, has(&STANDARD))
    }
}

/// Qué dificultades puede asumir un nivel.
pub fn capable_for(tier: Tier) -> Vec<&'static str> {
    Difficulty::ALL
        .into_iter()
        .filter(|d| tier >= d.required())
        .map(Difficulty::id)
        .collect()
}

#[derive(Clone, PartialEq, Debug)]
pub struct Candidate {
    /// Id del panel si ya está abierto; sin id habría que abrirlo.
    pub id: Option<String>,
    pub name: String,
    pub command: String,
    pub tier: Tier,
    pub busy: bool,
    /// Tareas terminadas y falladas por dificultad.
    pub history: Value,
}

impl Candidate {
    pub fn label(&self) -> String {
        match &self.id {
            Some(id) => format!("{} ({id})", self.name),
            None => format!("{} (por abrir)", self.name),
        }
    }
}

/// Con menos tareas de esa dificultad, el historial aún no dice nada.
const MIN_HISTORY: u64 = 3;

/// Coste por historial: 0 si suele acertar, hasta 40 si casi siempre falla.
fn history_penalty(history: &Value, d: Difficulty) -> i64 {
    let count = |key| history[d.id()][key].as_u64().unwrap_or(0);
    let (ok, fail) = (count("ok"), count("fail"));
    if ok + fail < MIN_HISTORY {
        0
    } else {
        (fail as f64 / (ok + fail) as f64 * 40.0).round() as i64
    }
}

/// Menor es mejor: libre antes que ocupado, abierto antes que nuevo, el justo antes que uno
/// sobrado y el que suele acertar antes que el que suele fallar.
fn cost(c: &Candidate, d: Difficulty) -> i64 {
    let spare = (c.tier as i64 - d.required() as i64).max(0);
    i64::from(c.busy) * 100
        + i64::from(c.id.is_none()) * 10
        + spare * 5
        + history_penalty(&c.history, d)
}

/// El mejor candidato para la dificultad y por qué. Si ninguno llega al nivel, el más capaz.
pub fn pick(candidates: &[Candidate], d: Difficulty) -> (Option<&Candidate>, String) {
    let enough = candidates
        .iter()
        .filter(|c| c.tier >= d.required())
        .min_by_key(|c| cost(c, d));
    if let Some(c) = enough {
        let reason = tv("m.assign.enough", &[("tier", c.tier.id()), ("d", d.id())]);
        return (Some(c), reason);
    }
    match candidates
        .iter()
        .min_by_key(|c| (std::cmp::Reverse(c.tier), cost(c, d)))
    {
        Some(c) => {
            let vars = [("required", d.required().id()), ("tier", c.tier.id())];
            (Some(c), tv("m.assign.none", &vars))
        }
        None => (None, tv("m.assign.unavailable", &[])),
    }
}

const HISTORY_KEY: &str = "agent_history";

/// El mismo agente con otro modelo es otro historial.
fn history_key(command: &str, model: Option<&str>) -> String {
    format!("{command}|{}", model.unwrap_or_default())
}

/// El historial de un agente y modelo; vacío si nunca hizo nada.
pub fn track_record(command: &str, model: Option<&str>) -> Value {
    storage::setting(HISTORY_KEY)
        .and_then(|mut all| all.get_mut(history_key(command, model)).map(Value::take))
        .unwrap_or_else(|| json!({}))
}

/// El historial con una tarea más anotada.
fn add_outcome(mut history: Map<String, Value>, key: &str, d: Difficulty, ok: bool) -> Value {
    let record = history.entry(key).or_insert_with(|| json!({}));
    if !record.is_object() {
        *record = json!({});
    }
    let previous = &record[d.id()];
    let count = |name| previous[name].as_u64().unwrap_or(0);
    let next = json!({ "ok": count("ok") + u64::from(ok), "fail": count("fail") + u64::from(!ok) });
    record[d.id()] = next;
    Value::Object(history)
}

pub fn record_outcome(command: &str, model: Option<&str>, d: Difficulty, ok: bool) {
    let history = match storage::setting(HISTORY_KEY) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let next = add_outcome(history, &history_key(command, model), d, ok);
    storage::set_setting(HISTORY_KEY, next);
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/assign.rs"]
mod tests;
