//! Las tareas delegadas: a quién se le pasó cada una, cómo va y cómo acabó.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::assign::Difficulty;

/// Sin salida durante este tiempo, el agente ya no está trabajando.
pub const BUSY_SECONDS: f64 = 4.0;
/// Un agente recién abierto aún no ha dado salida: se considera trabajando.
const STARTING: Duration = Duration::from_secs(8);
/// En silencio tanto tiempo sin avisar: se le recuerda `report_done`.
pub const NUDGE_SECONDS: f64 = 15.0;
/// Tras el recordatorio, este silencio sin aviso cuenta como terminado.
const REPORT_GRACE_SECONDS: f64 = 45.0;
/// Una tarea que dura más se le señala a quien la pasó.
pub const SLOW: Duration = Duration::from_secs(30 * 60);
pub const NUDGE: &str = "[Tutti] Si ya terminaste la tarea que te pasaron, llama a report_done (status done, blocked o failed, y un summary). Si sigues con ella, ignora este mensaje.";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Working,
    NeedsInput,
    Done,
    Blocked,
    Failed,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ReportStatus {
    Done,
    Blocked,
    Failed,
}

/// Lo que un agente dice de su tarea con `report_done`.
#[derive(Clone, Debug)]
pub struct Report {
    pub status: ReportStatus,
    pub summary: String,
    pub files: Vec<String>,
}

#[derive(Debug)]
pub struct Task {
    pub id: u64,
    pub agent_id: String,
    pub agent: String,
    pub command: String,
    pub caller: String,
    /// Su nombre, que se sigue mostrando aunque se cierre.
    pub caller_name: String,
    pub cwd: PathBuf,
    pub task: String,
    pub model: Option<String>,
    pub difficulty: Option<Difficulty>,
    pub started: Instant,
    pub ended: Option<Instant>,
    pub report: Option<Report>,
    /// Pregunta pendiente (`ask_leader`) y cuándo la hizo.
    pub asking: Option<(String, Instant)>,
    /// Quien la pasó ya sabe cómo acabó.
    pub notified: bool,
    pub nudged: bool,
    pub asked_input: bool,
    pub slow_noted: bool,
    pub scored: bool,
}

/// Lo que se ve ahora del agente que la lleva; `None` si ya no está abierto.
pub struct Seen {
    pub idle: f64,
    pub awaiting_input: bool,
    /// Habla con el servidor: tiene `report_done`, así que su silencio no basta.
    pub connected: bool,
}

impl Task {
    pub fn status(&mut self, seen: Option<Seen>) -> Status {
        if let Some(report) = &self.report {
            return match report.status {
                ReportStatus::Done => Status::Done,
                ReportStatus::Blocked => Status::Blocked,
                ReportStatus::Failed => Status::Failed,
            };
        }
        let Some(seen) = seen else {
            self.ended.get_or_insert_with(Instant::now);
            return Status::Closed;
        };
        if self.asking.is_some() {
            return Status::Blocked;
        }
        // El agente recibió otra tarea después: esta ya acabó.
        if self.ended.is_some() {
            return Status::Done;
        }
        if self.started.elapsed() < STARTING || seen.idle < BUSY_SECONDS {
            return Status::Working;
        }
        if seen.awaiting_input {
            return Status::NeedsInput;
        }
        if seen.connected && !(self.nudged && seen.idle >= REPORT_GRACE_SECONDS) {
            return Status::Working;
        }
        let quiet = Duration::from_secs_f64(seen.idle);
        self.ended = Instant::now().checked_sub(quiet);
        Status::Done
    }
}

pub fn one_line(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(max).collect()
}

/// Lo que se le escribe a quien pasó la tarea cuando acaba.
pub fn outcome_note(t: &Task, status: Status) -> String {
    let how = match status {
        Status::Done => "terminó",
        Status::Blocked => "se bloqueó en",
        Status::Failed => "no pudo hacer",
        _ => "se cerró sin terminar",
    };
    let id = &t.agent_id;
    let mut parts = vec![format!(
        "[Tutti] {} ({id}) {how} la tarea «{}».",
        t.agent,
        one_line(&t.task, 80)
    )];
    if let Some(report) = &t.report {
        parts.push(format!("Resumen: {}", one_line(&report.summary, 600)));
        if !report.files.is_empty() {
            let files: Vec<&str> = report.files.iter().take(20).map(String::as_str).collect();
            parts.push(format!("Archivos: {}.", files.join(", ")));
        }
    }
    parts.push(match status {
        Status::Done if t.report.is_some() => {
            "Revisa el resultado antes de darlo por bueno.".into()
        }
        Status::Done => format!(
            "No avisó con report_done: lee el resultado con read_agent_output(agent_id: \"{id}\")."
        ),
        Status::Blocked => format!("Contéstale con answer_agent(agent_id: \"{id}\", answer: ...)."),
        Status::Failed => "Decide si repartirla de otra forma o hacerla tú.".into(),
        _ => "Si aún hace falta, vuelve a repartirla con delegate_task.".into(),
    });
    parts.join(" ")
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/tasks.rs"]
mod tests;
