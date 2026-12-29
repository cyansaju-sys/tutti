//! Lo que se ve de una conversación y cómo lo cambia cada evento del puente (el `store/chat.ts` de
//! la app anterior).

use super::times;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Agent {
    Claude,
    Codex,
    Copilot,
    #[default]
    OpenCode,
}

pub const AGENTS: [Agent; 4] = [Agent::Claude, Agent::Codex, Agent::Copilot, Agent::OpenCode];

impl Agent {
    /// El nombre de su ejecutable, que es también el que entiende el puente.
    pub fn command(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Copilot => "copilot",
            Agent::OpenCode => "opencode",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Codex => "Codex",
            Agent::Copilot => "Copilot",
            // Por dentro es OpenCode: la interfaz lo dice al señalar su ficha.
            Agent::OpenCode => "Tutti Code",
        }
    }
}

/// Cuánto puede hacer el agente sin preguntar.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode {
    Manual,
    Edit,
    Plan,
    Explorer,
    /// El de partida, como en la app anterior.
    #[default]
    Auto,
}

pub const MODES: [Mode; 5] = [
    Mode::Manual,
    Mode::Edit,
    Mode::Plan,
    Mode::Explorer,
    Mode::Auto,
];

impl Mode {
    pub fn id(self) -> &'static str {
        match self {
            Mode::Manual => "manual",
            Mode::Edit => "edit",
            Mode::Plan => "plan",
            Mode::Explorer => "explorer",
            Mode::Auto => "auto",
        }
    }

    /// Las claves de su nombre y de su explicación.
    pub fn keys(self) -> (&'static str, &'static str) {
        match self {
            Mode::Manual => ("chat.mode.manual", "chat.mode.manualD"),
            Mode::Edit => ("chat.mode.edit", "chat.mode.editD"),
            Mode::Plan => ("chat.mode.plan", "chat.mode.planD"),
            Mode::Explorer => ("chat.mode.explorer", "chat.mode.explorerD"),
            Mode::Auto => ("chat.mode.auto", "chat.mode.autoD"),
        }
    }

    pub fn next(self) -> Self {
        let at = MODES.iter().position(|m| *m == self).unwrap_or(0);
        MODES[(at + 1) % MODES.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    User,
    Assistant,
    Thinking,
    Tool,
    Error,
}

/// El progreso de un subagente.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Task {
    /// `running`, `completed`, `failed` o `stopped`.
    pub status: String,
    pub tools: u64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Message {
    pub id: u64,
    pub role: Role,
    /// Lo dicho; en una herramienta, su nombre.
    pub text: String,
    /// Todavía se está escribiendo.
    pub live: bool,
    /// Solo herramientas: resumen, cambio, archivo, id y resultado.
    pub detail: String,
    pub body: String,
    pub file: Option<String>,
    pub tool: Option<String>,
    pub result: Option<String>,
    pub failed: bool,
    /// La herramienta Agent de cuyo subagente es.
    pub parent: Option<String>,
    /// En la herramienta Agent, el rol elegido.
    pub sub: Option<String>,
    pub task: Option<Task>,
    /// Solo mensajes del usuario: las imágenes enviadas, con su tamaño («238×44»).
    pub images: Vec<(std::path::PathBuf, String)>,
    /// Solo mensajes del usuario: la selección del editor que iba con él (archivo y líneas).
    pub snippet: Option<(std::path::PathBuf, Option<(usize, usize)>)>,
    /// Cuándo se escribió (segundos Unix); vacío en los que vienen del historial.
    pub sent: Option<u64>,
}

/// La hora local («2:05 PM») de un instante en segundos Unix.
pub fn clock(secs: u64) -> String {
    let Some((_, hour24, min)) = local_time(secs) else {
        return String::new();
    };
    let hour = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    let half = if hour24 < 12 { "AM" } else { "PM" };
    format!("{hour}:{min:02} {half}")
}

/// Día de la semana (0 = lunes), hora (0-23) y minuto locales de un instante Unix.
#[cfg(unix)]
pub fn local_time(secs: u64) -> Option<(u32, u32, u32)> {
    let time = secs as libc::time_t;
    // SAFETY: `tm` es un valor de solo números y `localtime_r` lo rellena sin guardar nada.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return None;
    }
    // `tm_wday` cuenta desde el domingo.
    Some((
        (tm.tm_wday as u32 + 6) % 7,
        tm.tm_hour as u32,
        tm.tm_min as u32,
    ))
}

/// Día de la semana (0 = lunes), hora (0-23) y minuto locales de un instante Unix.
#[cfg(windows)]
pub fn local_time(secs: u64) -> Option<(u32, u32, u32)> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

    // De 1601 (época de Windows) a 1970, en intervalos de 100 ns.
    let ticks = (secs + 11_644_473_600) * 10_000_000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    // SAFETY: ambas estructuras son de solo números y las funciones las rellenan.
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&file, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0
        {
            return None;
        }
        // `wDayOfWeek` cuenta desde el domingo.
        Some((
            (local.wDayOfWeek as u32 + 6) % 7,
            local.wHour as u32,
            local.wMinute as u32,
        ))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Permission {
    pub id: String,
    pub tool: String,
    pub input: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Question {
    pub question: String,
    pub header: String,
    pub multi: bool,
    /// Lo que se escriba no se muestra (una clave).
    pub secret: bool,
    /// Se contesta en un diálogo con buscador, no en la tarjeta.
    pub picker: bool,
    /// Dónde empieza cada grupo de opciones y su título.
    pub sections: Vec<(usize, String)>,
    /// Nombre y explicación.
    pub options: Vec<(String, String)>,
}

/// Una pregunta de Claude (puede traer varias).
#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub id: String,
    pub questions: Vec<Question>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub id: String,
    pub plan: String,
}

/// Lo gastado en la conversación.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Spent {
    pub cost: f64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(Default)]
pub struct Conversation {
    pub agent: Agent,
    pub messages: Vec<Message>,
    pub session: Option<String>,
    pub running: bool,
    pub permissions: Vec<Permission>,
    pub asks: Vec<Ask>,
    pub plans: Vec<Plan>,
    pub spent: Spent,
    /// El mensaje que Claude propone como siguiente.
    pub suggestion: Option<String>,
    next: u64,
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn option(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().map(str::to_owned)
}

fn question(value: &Value) -> Question {
    Question {
        question: text(value, "question"),
        header: text(value, "header"),
        multi: value["multiSelect"].as_bool().unwrap_or(false),
        secret: value["secret"].as_bool().unwrap_or(false),
        picker: value["picker"].as_bool().unwrap_or(false),
        sections: value["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| (s["at"].as_u64().unwrap_or(0) as usize, text(s, "title")))
            .collect(),
        options: value["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| (text(o, "label"), text(o, "description")))
            .collect(),
    }
}

impl Conversation {
    pub fn new(agent: Agent) -> Self {
        Self {
            agent,
            ..Self::default()
        }
    }

    pub fn add(&mut self, role: Role, text: impl Into<String>) -> &mut Message {
        self.next += 1;
        self.messages.push(Message {
            id: self.next,
            role,
            text: text.into(),
            live: false,
            detail: String::new(),
            body: String::new(),
            file: None,
            tool: None,
            result: None,
            failed: false,
            parent: None,
            sub: None,
            task: None,
            images: Vec::new(),
            snippet: None,
            sent: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs()),
        });
        let last = self.messages.len() - 1;
        &mut self.messages[last]
    }

    /// Cambia cada vez que hay algo nuevo que leer (para seguir el final).
    pub fn revision(&self) -> usize {
        let written: usize = self.messages.iter().map(|m| m.text.len()).sum();
        written + self.messages.len() + self.permissions.len() + self.asks.len() + self.plans.len()
    }

    /// El que se está escribiendo de ese tipo.
    fn live(&mut self, role: Role) -> Option<&mut Message> {
        self.messages
            .iter_mut()
            .rev()
            .find(|m| m.live && m.role == role)
    }

    fn tool_mut(&mut self, id: &str) -> Option<&mut Message> {
        self.messages
            .iter_mut()
            .rev()
            .find(|m| m.tool.as_deref() == Some(id))
    }

    pub fn apply(&mut self, event: &Value) {
        let thought = event["think"].as_bool() == Some(true);
        let role = if thought {
            Role::Thinking
        } else {
            Role::Assistant
        };
        match event["kind"].as_str().unwrap_or_default() {
            "session" => {
                self.session = option(event, "id");
                self.save_times();
            }
            "suggestion" => self.suggestion = option(event, "text"),
            "blockstart" => self.add(role, "").live = true,
            "delta" => {
                let more = text(event, "text");
                match self.live(role) {
                    Some(message) => message.text.push_str(&more),
                    None => self.add(role, more).live = true,
                }
            }
            // El bloque ya completo sustituye al que se iba escribiendo.
            kind @ ("text" | "thinking") => {
                let role = if kind == "text" {
                    Role::Assistant
                } else {
                    Role::Thinking
                };
                let full = text(event, "text");
                let parent = option(event, "parent");
                match self.live(role).filter(|_| parent.is_none()) {
                    Some(message) => {
                        message.text = full;
                        message.live = false;
                    }
                    None => self.add(role, full).parent = parent,
                }
            }
            "tool" => {
                let message = self.add(Role::Tool, text(event, "name"));
                message.tool = option(event, "id");
                message.detail = text(event, "input");
                message.body = text(event, "body");
                message.file = option(event, "file");
                message.parent = option(event, "parent");
                message.sub = option(event, "sub");
            }
            "toolResult" => {
                if let Some(message) = self.tool_mut(&text(event, "id")) {
                    message.result = Some(text(event, "text"));
                    message.failed = event["error"].as_bool().unwrap_or(false);
                }
            }
            "task" => {
                if let Some(message) = self.tool_mut(&text(event, "id")) {
                    let before = message.task.take().unwrap_or_default();
                    message.task = Some(Task {
                        status: text(event, "status"),
                        tools: event["tools"].as_u64().unwrap_or(before.tools),
                    });
                }
            }
            "usage" => {
                let n = |key: &str| event[key].as_u64().unwrap_or(0);
                self.spent.cost += event["cost"].as_f64().unwrap_or(0.0);
                self.spent.input += n("input");
                self.spent.output += n("output");
                self.spent.cache_read += n("cacheRead");
                self.spent.cache_write += n("cacheWrite");
            }
            "permission" => self.permissions.push(Permission {
                id: text(event, "id"),
                tool: text(event, "tool"),
                input: text(event, "input"),
            }),
            "question" => self.asks.push(Ask {
                id: text(event, "id"),
                questions: event["questions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(question)
                    .collect(),
            }),
            "plan" => self.plans.push(Plan {
                id: text(event, "id"),
                plan: text(event, "plan"),
            }),
            "error" => {
                self.add(Role::Error, text(event, "message"));
            }
            "done" => self.finish(),
            _ => {}
        }
    }

    /// La respuesta terminó (o se cortó): nada queda a medias.
    pub fn finish(&mut self) {
        self.running = false;
        self.permissions.clear();
        self.asks.clear();
        self.plans.clear();
        self.messages
            .retain(|m| !(m.live && m.text.trim().is_empty()));
        for message in &mut self.messages {
            message.live = false;
            if let Some(task) = &mut message.task
                && task.status == "running"
            {
                task.status = "stopped".into();
            }
        }
    }

    /// Guarda la hora de los mensajes del usuario, para verla al retomar la sesión.
    pub fn save_times(&self) {
        let Some(session) = &self.session else {
            return;
        };
        let times: Vec<u64> = self
            .messages
            .iter()
            .filter(|m| m.role == Role::User)
            .map(|m| m.sent.unwrap_or(0))
            .collect();
        times::save(session, &times);
    }

    /// Los mensajes guardados de una sesión que se retoma.
    pub fn load(&mut self, history: &Value) {
        let times = self.session.as_deref().map(times::load).unwrap_or_default();
        let mut users = 0;
        for item in history.as_array().into_iter().flatten() {
            let role = match item["role"].as_str() {
                Some("user") => Role::User,
                Some("assistant") => Role::Assistant,
                Some("thinking") => Role::Thinking,
                Some("tool") => Role::Tool,
                _ => continue,
            };
            let message = self.add(role, text(item, "text"));
            message.detail = text(item, "detail");
            message.body = text(item, "body");
            message.file = option(item, "file");
            message.tool = option(item, "id");
            message.result = option(item, "result");
            message.failed = item["error"].as_bool().unwrap_or(false);
            message.parent = option(item, "parent");
            message.sub = option(item, "sub");
            message.sent = None;
            if role == Role::User {
                message.sent = times.get(users).copied().filter(|&t| t > 0);
                users += 1;
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/conversation.rs"]
mod tests;
