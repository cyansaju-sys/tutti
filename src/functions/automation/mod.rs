//! Automatizaciones: sesiones del agente que se lanzan solas a una hora o a mano. Cada una es un
//! `*.automation.md` en la carpeta `automations` de Tutti del proyecto: la cabecera lleva el nombre, el
//! agente y el horario, y el cuerpo es la tarea que se le da.

use std::path::{Path, PathBuf};

use crate::functions::chat::conversation::local_time;
use crate::functions::editor::files;
use crate::functions::mcp::write_atomic;
use crate::functions::system::storage;
use crate::functions::tutti;
use crate::i18n::{t, tv};

const EXT: &str = ".automation.md";
/// Dónde se guarda cuándo corrió cada una (el contenido de `.tutti` se versiona; esto no).
const RUNS: &str = "automation_runs";
pub const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// Cuándo se ejecuta. Los días van de 0 (lunes) a 6 (domingo), en hora local.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Schedule {
    Manual,
    Daily { hour: u32, minute: u32 },
    Weekly { day: u32, hour: u32, minute: u32 },
}

impl Schedule {
    /// Como se escribe en el archivo: `manual`, `daily 09:00` o `weekly mon 09:00`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let kind = words.next()?.to_lowercase();
        let time = |word: Option<&str>| {
            let (h, m) = word?.split_once(':')?;
            let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
            (h < 24 && m < 60).then_some((h, m))
        };
        match kind.as_str() {
            "manual" => Some(Schedule::Manual),
            "daily" => {
                let (hour, minute) = time(words.next())?;
                Some(Schedule::Daily { hour, minute })
            }
            "weekly" => {
                let day = words.next()?.to_lowercase();
                let day = DAYS.iter().position(|d| *d == day)? as u32;
                let (hour, minute) = time(words.next())?;
                Some(Schedule::Weekly { day, hour, minute })
            }
            _ => None,
        }
    }

    pub fn to_text(self) -> String {
        match self {
            Schedule::Manual => "manual".to_owned(),
            Schedule::Daily { hour, minute } => format!("daily {hour:02}:{minute:02}"),
            Schedule::Weekly { day, hour, minute } => {
                format!("weekly {} {hour:02}:{minute:02}", DAYS[day as usize % 7])
            }
        }
    }

    /// Para enseñarlo: «Diariamente a las 09:00».
    pub fn label(self) -> String {
        match self {
            Schedule::Manual => t("auto.manual").to_owned(),
            Schedule::Daily { hour, minute } => {
                tv("auto.daily", &[("time", &format!("{hour:02}:{minute:02}"))])
            }
            Schedule::Weekly { day, hour, minute } => tv(
                "auto.weekly",
                &[
                    ("day", t(&format!("auto.day.{}", DAYS[day as usize % 7]))),
                    ("time", &format!("{hour:02}:{minute:02}")),
                ],
            ),
        }
    }

    /// ¿Toca ejecutarla ahora? Si hoy ya pasó su hora y no corrió desde entonces, sí: así, abrir la
    /// app más tarde ese mismo día no se la salta. `last_run` y `now` son segundos Unix.
    pub fn due(self, last_run: Option<u64>, now: u64) -> bool {
        let Some((weekday, hour, minute)) = local_time(now) else {
            return false;
        };
        let (day, at) = match self {
            Schedule::Manual => return false,
            Schedule::Daily { hour, minute } => (None, hour * 60 + minute),
            Schedule::Weekly { day, hour, minute } => (Some(day), hour * 60 + minute),
        };
        let current = hour * 60 + minute;
        if current < at || day.is_some_and(|d| d != weekday) {
            return false;
        }
        // Cuándo empezó el minuto programado de hoy.
        let slot = now - u64::from(current - at) * 60 - now % 60;
        last_run.is_none_or(|run| run < slot)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Automation {
    /// El nombre del archivo sin `.automation.md`; vacío mientras no se ha guardado.
    pub id: String,
    pub name: String,
    /// El ejecutable del agente («claude», «codex»…).
    pub agent: String,
    pub schedule: Schedule,
    pub enabled: bool,
    pub prompt: String,
}

impl Automation {
    pub fn new(agent: &str) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            agent: agent.to_owned(),
            schedule: Schedule::Daily { hour: 9, minute: 0 },
            enabled: true,
            prompt: String::new(),
        }
    }

    /// Lee un archivo: `---`, líneas «clave: valor», `---` y la tarea.
    pub fn parse(id: &str, text: &str) -> Option<Self> {
        let rest = text.trim_start().strip_prefix("---")?;
        let (head, body) = rest.split_once("\n---")?;
        let mut auto = Self::new("opencode");
        auto.id = id.to_owned();
        auto.name = id.to_owned();
        for line in head.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim().trim_matches(['"', '\'']);
            match key.trim() {
                "name" => auto.name = value.to_owned(),
                "agent" => auto.agent = value.to_owned(),
                "schedule" => auto.schedule = Schedule::parse(value)?,
                "enabled" => auto.enabled = value != "false",
                _ => {}
            }
        }
        auto.prompt = body
            .split_once('\n')
            .map_or("", |(_, b)| b)
            .trim()
            .to_owned();
        (!auto.prompt.is_empty()).then_some(auto)
    }

    pub fn render(&self) -> String {
        format!(
            "---\nname: {}\nagent: {}\nschedule: {}\nenabled: {}\n---\n\n{}\n",
            self.name.replace('\n', " "),
            self.agent,
            self.schedule.to_text(),
            self.enabled,
            self.prompt.trim()
        )
    }
}

pub fn dir(project: &Path) -> PathBuf {
    tutti::tutti_dir(project).join("automations")
}

/// Las del proyecto, por nombre. Los archivos que no se entienden se saltan.
pub fn list(project: &Path) -> Vec<Automation> {
    let mut out: Vec<Automation> = tutti::list(&dir(project))
        .into_iter()
        .filter(|(_, _, is_dir)| !is_dir)
        .filter_map(|(file, path, _)| {
            let id = file.strip_suffix(EXT)?;
            Automation::parse(id, &std::fs::read_to_string(path).ok()?)
        })
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Guarda `auto` (nueva o existente) y devuelve su id. Una nueva nunca pisa a otra.
pub fn save(project: &Path, auto: &Automation) -> Result<String, String> {
    let name = auto.name.trim();
    if name.is_empty() || auto.prompt.trim().is_empty() {
        return Err(t("auto.incomplete").to_owned());
    }
    let id = if auto.id.is_empty() {
        let base = match tutti::slug(name) {
            slug if slug.is_empty() => "automation".to_owned(),
            slug => slug,
        };
        let mut id = base.clone();
        let mut n = 2;
        while dir(project).join(format!("{id}{EXT}")).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    } else {
        auto.id.clone()
    };
    write_atomic(&dir(project).join(format!("{id}{EXT}")), &auto.render())?;
    Ok(id)
}

/// A la papelera.
pub fn delete(project: &Path, id: &str) -> Result<(), String> {
    files::trash(&dir(project).join(format!("{id}{EXT}")))
}

/// Copia un `.automation.md` de fuera a la carpeta, sin pisar nada.
pub fn import(project: &Path, source: &Path) -> Result<String, String> {
    let file = source
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| n.ends_with(EXT))
        .ok_or_else(|| t("auto.notFile").to_owned())?;
    let text = std::fs::read_to_string(source).map_err(|e| e.to_string())?;
    let stem = file.trim_end_matches(EXT);
    let auto = Automation::parse(stem, &text).ok_or_else(|| t("auto.notFile").to_owned())?;
    save(
        project,
        &Automation {
            id: String::new(),
            ..auto
        },
    )
}

fn key(project: &Path, id: &str) -> String {
    format!("{}/{id}", project.display())
}

/// Cuándo corrió por última vez (segundos Unix).
pub fn last_run(project: &Path, id: &str) -> Option<u64> {
    storage::setting(RUNS)?.get(key(project, id))?.as_u64()
}

pub fn mark_run(project: &Path, id: &str, now: u64) {
    let mut runs = storage::setting(RUNS)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    runs.insert(key(project, id), now.into());
    storage::set_setting(RUNS, runs.into());
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Las activas del proyecto a las que les toca correr ahora.
pub fn due(project: &Path, now: u64) -> Vec<Automation> {
    list(project)
        .into_iter()
        .filter(|a| a.enabled && a.schedule.due(last_run(project, &a.id), now))
        .collect()
}

/// Un punto de partida que se revisa antes de crearlo.
pub struct Template {
    pub name: String,
    pub description: String,
    pub automation: Automation,
}

pub fn templates(agent: &str) -> Vec<Template> {
    let make = |n: u8, schedule: Schedule| {
        let mut automation = Automation::new(agent);
        automation.name = t(&format!("auto.t{n}.name")).to_owned();
        automation.prompt = t(&format!("auto.t{n}.prompt")).to_owned();
        automation.schedule = schedule;
        Template {
            name: automation.name.clone(),
            description: t(&format!("auto.t{n}.desc")).to_owned(),
            automation,
        }
    };
    vec![
        make(1, Schedule::Daily { hour: 9, minute: 0 }),
        make(2, Schedule::Daily { hour: 9, minute: 0 }),
        make(
            3,
            Schedule::Weekly {
                day: 0,
                hour: 9,
                minute: 0,
            },
        ),
    ]
}

/// Lo que se le pide a un agente para crear una automatización conversando.
pub fn ask_to_create(project: &Path) -> String {
    tv(
        "auto.askAgent",
        &[("dir", &dir(project).display().to_string()), ("ext", EXT)],
    )
}

#[cfg(test)]
#[path = "../../../tests/functions/automation/mod.rs"]
mod tests;
