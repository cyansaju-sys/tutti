//! El chat del modo agente: manda los mensajes al puente y lleva la conversación que se ve.

mod aside;
pub(crate) mod client;
pub mod commands;
pub mod conversation;
pub mod images;
pub mod mentions;
pub mod models;
pub mod mods;
pub mod recall;
pub mod times;

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{Map, Value, json};

pub use aside::{Aside, question as aside_question};
use client::Client;
pub use conversation::{Agent, Conversation, MODES, Mode, Role};

use crate::functions::ai::usage::tokens;
use crate::functions::editor::lsp::Wake;
use crate::functions::{
    ai::{agent_ref, agents},
    system::{prefs, storage},
};
use crate::i18n::{t, tv};

/// Las herramientas permitidas «siempre» en cada proyecto, con la clave de la app anterior.
const ALLOW: &str = "chat.allow";

#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    pub value: String,
    pub name: String,
    pub description: String,
    pub efforts: Vec<String>,
    /// Puede contar su razonamiento.
    pub thinking: bool,
}

/// Lo que se decide ante el plan de Claude.
#[derive(Clone, PartialEq, Debug)]
pub enum PlanAnswer {
    Approve,
    ApproveEdits,
    Revise(String),
}

/// Un comando «/» que se puede escribir en la caja.
#[derive(Clone, PartialEq, Debug)]
pub struct Slash {
    pub name: String,
    pub description: String,
    pub hint: String,
}

/// Qué se hace con lo que conteste un script.
enum Then {
    /// Un comando «/»: su nota y/o el mensaje para el agente.
    Command,
    /// Los mods de `send`: lo que iba a salir, para enviarlo (reescrito) o descartarlo.
    PreSend { text: String, images: Vec<PathBuf> },
    /// Los mods de `done`: una nota y/o un mensaje de seguimiento.
    Done,
}

/// Un script en marcha, con la conversación que lo lanzó.
struct Running {
    tab: u64,
    receive: std::sync::mpsc::Receiver<commands::Outcome>,
    then: Then,
}

enum Waiting {
    Models(Agent),
    Commands(Agent),
    /// La conversación a la que le toca.
    History(u64),
    /// El envío: si falla, la respuesta no va a llegar.
    Send(u64),
    /// Una pregunta al margen.
    Aside(u64),
    /// «/mcp»: la conversación a la que se le cuenta cómo quedaron los servidores.
    Mcp(u64),
}

/// Un servidor MCP y cómo está: `status` es el del agente («connected», «failed»…) o vacío si no lo dice.
#[derive(Clone, Debug, Default)]
pub struct McpServer {
    pub name: String,
    pub status: String,
    pub error: String,
    /// De dónde sale: «project» (esta carpeta), «shared» (`.mcp.json`) o «global»; vacío si no se sabe.
    pub scope: String,
}

/// Una conversación abierta. Todas pueden estar respondiendo a la vez.
#[derive(Default)]
pub struct Tab {
    pub id: u64,
    pub conversation: Conversation,
    pub mode: Mode,
    /// Imágenes que irán con el próximo mensaje.
    pub attached: Vec<PathBuf>,
    /// La selección del editor que irá con el próximo mensaje: archivo y líneas.
    /// El archivo que va con el próximo mensaje y, si hay selección, sus líneas.
    pub snippet: Option<(PathBuf, Option<(usize, usize)>)>,
    /// Los mensajes escritos mientras respondía.
    queue: Vec<String>,
    /// El hilo de preguntas al margen («/btw») y si su panel está abierto.
    pub asides: Vec<Aside>,
    pub aside_open: bool,
    /// La vuelta en curso: lo de otras ya no interesa.
    run: u64,
    /// La vuelta en curso la lanzó un mod de «done»: no los vuelve a lanzar.
    chained: bool,
}

impl Tab {
    /// Sin nada que perder: se puede reutilizar o quitar.
    pub fn blank(&self) -> bool {
        self.conversation.messages.is_empty()
            && self.conversation.session.is_none()
            && !self.conversation.running
    }

    /// El primer mensaje, que hace de título; `None` si aún no hay.
    pub fn title(&self) -> Option<String> {
        let first = self
            .conversation
            .messages
            .iter()
            .find(|m| m.role == Role::User)?;
        // Mandado solo un archivo, se llama como él.
        if first.text.is_empty()
            && let Some((path, _)) = &first.snippet
        {
            return Some(path.file_name()?.to_string_lossy().into_owned());
        }
        Some(first.text.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

/// Las conversaciones del proyecto. Se comporta como la que está delante (`Deref`).
pub struct Chat {
    /// Nunca está vacía.
    tabs: Vec<Tab>,
    current: usize,
    last_id: u64,
    last_run: u64,
    project: Option<PathBuf>,
    client: Option<Client>,
    wake: Option<Wake>,
    models: HashMap<Agent, Vec<Model>>,
    asked_models: Vec<Agent>,
    commands: HashMap<Agent, Vec<Slash>>,
    asked_commands: Vec<Agent>,
    pending: HashMap<u64, Waiting>,
    /// Scripts de comandos «/» en marcha, con la conversación que los lanzó.
    scripts: Vec<Running>,
    mcp: Vec<McpServer>,
    mcp_busy: bool,
    /// El agente pudo cambiar archivos desde la última vez que se preguntó.
    touched: bool,
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            tabs: vec![Tab::default()],
            current: 0,
            last_id: 0,
            last_run: 0,
            project: None,
            client: None,
            wake: None,
            models: HashMap::new(),
            asked_models: Vec::new(),
            commands: HashMap::new(),
            asked_commands: Vec::new(),
            pending: HashMap::new(),
            scripts: Vec::new(),
            mcp: Vec::new(),
            mcp_busy: false,
            touched: false,
        }
    }
}

impl Deref for Chat {
    type Target = Tab;

    fn deref(&self) -> &Tab {
        &self.tabs[self.current]
    }
}

impl DerefMut for Chat {
    fn deref_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }
}

/// El nombre de pila para saludar: el `user.name` de git o, si no hay, el usuario del sistema.
pub fn user_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let first = |name: String| name.split_whitespace().next().map(str::to_owned);
        let home = crate::functions::mcp::home();
        crate::functions::git::run(&home, &["config", "--global", "user.name"])
            .ok()
            .and_then(first)
            .or_else(|| {
                std::env::var("USER")
                    .or_else(|_| std::env::var("USERNAME"))
                    .ok()
                    .and_then(first)
            })
            .unwrap_or_default()
    })
}

/// Los comandos de Codex que el chat sabe cumplir: el SDK no tiene su lista.
fn codex_commands() -> Vec<Slash> {
    [
        ("clear", "chat.cxClear", ""),
        ("new", "chat.cxNew", ""),
        ("init", "chat.cxInit", ""),
        ("review", "chat.cxReview", "chat.cxReviewHint"),
    ]
    .into_iter()
    .map(|(name, description, hint)| Slash {
        name: name.to_owned(),
        description: t(description).to_owned(),
        hint: if hint.is_empty() {
            String::new()
        } else {
            t(hint).to_owned()
        },
    })
    .collect()
}

/// «/usage»: lo gasta la conversación, para todos los agentes. Lo resuelve Tutti.
fn usage_command() -> Slash {
    Slash {
        name: "usage".to_owned(),
        description: t("chat.usageDesc").to_owned(),
        hint: String::new(),
    }
}

/// «/mcp»: reinicia los servidores MCP, para todos los agentes. Lo resuelve Tutti.
fn mcp_command() -> Slash {
    Slash {
        name: "mcp".to_owned(),
        description: t("chat.mcpDesc").to_owned(),
        hint: String::new(),
    }
}

fn btw_command() -> Slash {
    Slash {
        name: "btw".to_owned(),
        description: t("chat.btwDesc").to_owned(),
        hint: t("chat.btwHint").to_owned(),
    }
}

/// Los de OpenCode que su API no lista: los resuelven Tutti y el puente.
fn opencode_commands() -> Vec<Slash> {
    [
        ("connect", "oc.connectDesc", t("oc.connectHint")),
        ("models", "oc.modelsDesc", ""),
        ("new", "oc.newDesc", ""),
        ("compact", "oc.compactDesc", ""),
        ("undo", "oc.undoDesc", ""),
        ("redo", "oc.redoDesc", ""),
    ]
    .into_iter()
    .map(|(name, description, hint)| Slash {
        name: name.to_owned(),
        description: t(description).to_owned(),
        hint: hint.to_owned(),
    })
    .collect()
}

/// Lo que dice «/connect», en el idioma de la interfaz.
fn connect_texts() -> Value {
    json!({
        "provider": t("oc.provider"),
        "already": t("oc.already"),
        "method": t("oc.method"),
        "apiKey": t("oc.apiKey"),
        "key": t("oc.key"),
        "code": t("oc.code"),
        "unknown": t("oc.unknown"),
        "noMethod": t("oc.noMethod"),
        "connected": t("oc.connected"),
        "failed": t("oc.failed"),
        "popular": t("oc.popular"),
        "services": t("oc.services"),
        "noSession": t("oc.noSession"),
        "compacted": t("oc.compacted"),
        "undone": t("oc.undone"),
        "redone": t("oc.redone"),
    })
}

fn slash(value: &Value) -> Slash {
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
    Slash {
        name: text("name"),
        description: text("description"),
        hint: text("hint"),
    }
}

fn setting(name: &str, agent: Agent) -> String {
    storage::setting(&format!("chat.{name}.{}", agent.command()))
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn allowed(project: &Path) -> Vec<String> {
    storage::setting(ALLOW)
        .and_then(|v| serde_json::from_value(v[project.to_string_lossy().as_ref()].clone()).ok())
        .unwrap_or_default()
}

fn allow_always(project: &Path, tool: &str) {
    let mut all: Map<String, Value> = storage::setting(ALLOW)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut tools = allowed(project);
    if !tools.iter().any(|t| t == tool) {
        tools.push(tool.to_owned());
    }
    all.insert(project.to_string_lossy().into_owned(), tools.into());
    storage::set_setting(ALLOW, all.into());
}

fn executable(agent: Agent) -> Option<PathBuf> {
    agents::detect()
        .into_iter()
        .find(|a| !a.custom && a.command == agent.command())
        .map(|a| a.path)
}

fn model(value: &Value) -> Model {
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
    Model {
        value: text("value"),
        name: text("name"),
        description: text("description"),
        efforts: value["efforts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e.as_str().map(str::to_owned))
            .collect(),
        thinking: value["thinking"].as_bool().unwrap_or(false),
    }
}

impl Chat {
    /// Atiende lo que haya llegado. Al cambiar de proyecto se cierran las conversaciones.
    pub fn sync(&mut self, project: Option<&Path>, wake: &Wake) {
        self.wake = Some(wake.clone());
        if self.project.as_deref() != project {
            self.reset();
            self.project = project.map(Path::to_path_buf);
        }
        while let Some(message) = self.client.as_ref().and_then(Client::receive) {
            match message {
                Some(message) => self.handle(&message),
                None => self.bridge_died(),
            }
        }
        self.finish_scripts();
        let waiting: Vec<u64> = self
            .tabs
            .iter()
            .filter(|t| !t.conversation.running && !t.queue.is_empty())
            .map(|t| t.id)
            .collect();
        for id in waiting {
            self.with(id, |chat| {
                let text = std::mem::take(&mut chat.queue).join("\n\n");
                chat.send(&text);
            });
        }
    }

    /// Recoge lo que contestaron los scripts (comandos y mods): notas en el chat y mensajes al agente.
    fn finish_scripts(&mut self) {
        let mut done = Vec::new();
        let mut at = 0;
        while at < self.scripts.len() {
            match self.scripts[at].receive.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => at += 1,
                Ok(outcome) => {
                    let run = self.scripts.remove(at);
                    done.push((run.tab, run.then, outcome));
                }
                Err(_) => {
                    self.scripts.remove(at);
                }
            }
        }
        for (id, then, outcome) in done {
            self.with(id, |chat| chat.after_script(then, outcome));
        }
    }

    fn after_script(&mut self, then: Then, outcome: commands::Outcome) {
        if !matches!(then, Then::Done) {
            self.conversation.running = false;
        }
        if let Some(error) = outcome.error {
            let text = tv("chat.scriptFailed", &[("error", &error)]);
            self.conversation.add(Role::Error, text);
        }
        if let Some(message) = outcome.message {
            self.conversation.add(Role::Assistant, message);
        }
        match then {
            Then::Command => {
                if let Some(text) = outcome.send {
                    self.deliver(&text, false);
                }
            }
            Then::PreSend { text, images } => match outcome.block {
                Some(reason) => {
                    self.conversation.add(Role::Error, reason);
                }
                None => self.dispatch(outcome.text.unwrap_or(text), images),
            },
            Then::Done => {
                if let Some(text) = outcome.send {
                    // Lo que responda a este seguimiento no vuelve a lanzar los mods.
                    self.chained = true;
                    self.deliver(&text, false);
                }
            }
        }
    }

    /// Lanza los mods de `done` con lo último que contestó el agente.
    fn run_done_mods(&mut self, id: u64) {
        let (Some(project), Some(tab)) = (
            self.project.clone(),
            self.tabs.iter_mut().find(|t| t.id == id),
        ) else {
            return;
        };
        if std::mem::take(&mut tab.chained) {
            return;
        }
        let reply = tab
            .conversation
            .messages
            .iter()
            .rev()
            .find(|m| m.role == Role::Assistant)
            .map(|m| m.text.clone())
            .unwrap_or_default();
        let context = mods::Context {
            project: &project,
            agent: tab.conversation.agent.command(),
            mode: tab.mode.id(),
            session: tab.conversation.session.as_deref(),
            text: "",
            reply: &reply,
        };
        if let Some(receive) = mods::run(mods::Event::Done, &context, self.wake.clone()) {
            self.scripts.push(Running {
                tab: id,
                receive,
                then: Then::Done,
            });
        }
    }

    fn bridge_died(&mut self) {
        self.client = None;
        self.pending.clear();
        self.asked_models.clear();
        self.asked_commands.clear();
        self.drop_asides(t("chat.bridgeStopped"));
        for tab in self.tabs.iter_mut().filter(|t| t.conversation.running) {
            tab.conversation.add(Role::Error, t("chat.bridgeStopped"));
            tab.conversation.finish();
        }
    }

    fn handle(&mut self, message: &Value) {
        let event = &message["event"];
        if event["kind"] == "btw" {
            self.aside_event(event);
            return;
        }
        if event.is_object() {
            let run = event["run"].as_u64();
            let Some(tab) = self.tabs.iter_mut().find(|t| Some(t.run) == run) else {
                return;
            };
            tab.conversation.apply(event);
            let finished = (event["kind"] == "done").then_some(tab.id);
            // Se conectó un proveedor: sus modelos se vuelven a pedir.
            if event["kind"] == "reload" {
                let agent = tab.conversation.agent;
                self.asked_models.retain(|a| *a != agent);
            }
            if matches!(event["kind"].as_str(), Some("toolResult" | "done")) {
                self.touched = true;
            }
            if let Some(id) = finished {
                self.run_done_mods(id);
            }
            return;
        }
        let Some(waiting) = message["id"]
            .as_u64()
            .and_then(|id| self.pending.remove(&id))
        else {
            return;
        };
        let error = message["error"].as_str();
        let failed = |e: &str| tv("br.failed", &[("error", e)]);
        let result = message["result"].as_array().into_iter().flatten();
        match waiting {
            Waiting::Models(agent) => {
                self.models.insert(agent, result.map(model).collect());
            }
            Waiting::Commands(agent) => {
                let mut list = match agent {
                    Agent::Codex => codex_commands(),
                    // «/btw» lo resuelve Tutti, no el SDK.
                    Agent::Claude => vec![btw_command()],
                    Agent::Copilot => Vec::new(),
                    Agent::OpenCode => opencode_commands(),
                };
                list.push(usage_command());
                list.push(mcp_command());
                // Los propios del proyecto valen para todos; no pisan a los del agente.
                if let Some(project) = &self.project {
                    list.extend(commands::list(project));
                }
                list.extend(result.map(slash).filter(|c| {
                    !matches!(c.name.as_str(), "usage" | "mcp")
                        && (agent != Agent::Claude || c.name != "btw")
                }));
                let mut seen = std::collections::HashSet::new();
                list.retain(|c| seen.insert(c.name.clone()));
                self.commands.insert(agent, list);
            }
            Waiting::History(id) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    match error {
                        Some(e) => {
                            tab.conversation.add(Role::Error, failed(e));
                        }
                        None => tab.conversation.load(&message["result"]),
                    }
                }
            }
            Waiting::Mcp(id) => {
                self.mcp_busy = false;
                match error {
                    Some(e) => {
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                            tab.conversation.add(Role::Error, failed(e));
                        }
                    }
                    None => {
                        let text =
                            |s: &Value, key: &str| s[key].as_str().unwrap_or_default().to_owned();
                        let rank = |scope: &str| match scope {
                            "project" => 0,
                            "shared" => 1,
                            "global" => 2,
                            _ => 3,
                        };
                        self.mcp = message["result"]["servers"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|s| McpServer {
                                name: text(s, "name"),
                                status: text(s, "status"),
                                error: text(s, "error"),
                                scope: text(s, "scope"),
                            })
                            .collect();
                        self.mcp.sort_by_key(|s| rank(&s.scope));
                    }
                }
            }
            Waiting::Aside(id) => {
                if let Some(e) = error {
                    self.fail_aside(id, failed(e));
                }
            }
            Waiting::Send(id) => {
                if let Some(e) = error
                    && let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
                {
                    tab.conversation.add(Role::Error, failed(e));
                    tab.conversation.finish();
                }
            }
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Result<u64, String> {
        if self.client.is_none() {
            let wake = self
                .wake
                .clone()
                .unwrap_or_else(|| std::sync::Arc::new(|| {}));
            self.client = Some(Client::start(wake)?);
        }
        let client = self.client.as_mut().ok_or_else(|| t("br.missing"))?;
        Ok(client.request(method, params))
    }

    /// Los modelos del agente de la conversación; la primera vez se piden.
    pub fn models(&mut self) -> &[Model] {
        let agent = self.conversation.agent;
        if !cfg!(test) && !self.asked_models.contains(&agent) && self.wake.is_some() {
            self.asked_models.push(agent);
            let params = json!({
                "agent": agent.command(),
                "executable": executable(agent),
                "project": self.project,
            });
            if let Ok(id) = self.request("chatModels", params) {
                self.pending.insert(id, Waiting::Models(agent));
            }
        }
        self.models.get(&agent).map_or(&[], Vec::as_slice)
    }

    /// Los comandos «/» del agente de la conversación; la primera vez se piden. `None` mientras llegan.
    pub fn commands(&mut self) -> Option<&[Slash]> {
        let agent = self.conversation.agent;
        if !cfg!(test) && !self.asked_commands.contains(&agent) && self.wake.is_some() {
            self.asked_commands.push(agent);
            let params = json!({
                "agent": agent.command(),
                "executable": executable(agent),
                "project": self.project,
            });
            if let Ok(id) = self.request("chatCommands", params) {
                self.pending.insert(id, Waiting::Commands(agent));
            }
        }
        self.commands.get(&agent).map(Vec::as_slice)
    }

    /// El modelo elegido (o el primero de la lista).
    pub fn model(&self) -> Option<&Model> {
        let list = self.models.get(&self.conversation.agent)?;
        let chosen = setting("model", self.conversation.agent);
        list.iter()
            .find(|m| m.value == chosen)
            .or_else(|| list.first())
    }

    pub fn set_model(&self, value: &str) {
        let agent = self.conversation.agent;
        let before = self.model().map(|m| m.value.clone()).unwrap_or_default();
        let recent = models::remember(&self.recent_models(), &before, value);
        let key = format!("chat.recent.{}", agent.command());
        storage::set_setting(&key, recent.into());
        let key = format!("chat.model.{}", agent.command());
        storage::set_setting(&key, value.into());
    }

    /// Los últimos modelos elegidos con el agente de la conversación.
    pub fn recent_models(&self) -> Vec<String> {
        let key = format!("chat.recent.{}", self.conversation.agent.command());
        storage::setting(&key)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    /// El esfuerzo elegido, si el modelo lo admite.
    pub fn effort(&self) -> Option<String> {
        let efforts = &self.model()?.efforts;
        let chosen = setting("effort", self.conversation.agent);
        [chosen.as_str(), "medium"]
            .iter()
            .find_map(|wanted| efforts.iter().find(|e| e == wanted))
            .or_else(|| efforts.first())
            .cloned()
    }

    pub fn set_effort(&self, value: &str) {
        let key = format!("chat.effort.{}", self.conversation.agent.command());
        storage::set_setting(&key, value.into());
    }

    pub fn queued(&self) -> &[String] {
        &self.queue
    }

    pub fn unqueue(&mut self, index: usize) {
        if index < self.queue.len() {
            self.queue.remove(index);
        }
    }

    /// Envía el mensaje; si está respondiendo, espera su turno.
    pub fn send(&mut self, text: &str) {
        self.deliver(text, true);
    }

    /// `show`: el texto es lo que escribió quien usa el chat y sale como su mensaje; si no, es lo que
    /// devolvió un script de comando y solo lo recibe el agente.
    fn deliver(&mut self, text: &str, show: bool) {
        let text = text.trim();
        let Some(project) = self.project.clone() else {
            return;
        };
        if text.is_empty() && self.attached.is_empty() && self.snippet.is_none() {
            return;
        }
        let agent = self.conversation.agent;
        let snippet = self.snippet.take();
        // El agente recibe «ruta:líneas» tras el texto; la burbuja solo lo muestra aparte.
        let reference = snippet.as_ref().map(|(path, lines)| match lines {
            Some(lines) => agent_ref::selection(agent.command(), &project, path, *lines, ""),
            None => agent_ref::reference(agent.command(), &project, path),
        });
        // Se puede mandar el archivo solo, sin escribir nada.
        let join = |reference: &String| {
            format!("{text}\n\n{}", reference.trim_end())
                .trim_start()
                .to_owned()
        };
        if self.conversation.running {
            self.queue
                .push(reference.as_ref().map_or_else(|| text.to_owned(), join));
            return;
        }
        let to_agent = reference.as_ref().map_or_else(|| text.to_owned(), join);
        if show && let Some(script) = commands::script(&project, text) {
            self.conversation.suggestion = None;
            self.conversation.add(Role::User, text);
            self.conversation.save_times();
            self.conversation.running = true;
            let receive = script.run(&project, agent.command(), self.wake.clone());
            self.scripts.push(Running {
                tab: self.id,
                receive,
                then: Then::Command,
            });
            return;
        }
        let images = std::mem::take(&mut self.attached);
        let sent: Vec<_> = images
            .iter()
            .map(|image| {
                let size = ::image::image_dimensions(image)
                    .map_or_else(|_| String::new(), |(w, h)| format!("{w}×{h}"));
                (image.clone(), size)
            })
            .collect();
        self.conversation.suggestion = None;
        if show {
            let message = self.conversation.add(Role::User, text);
            message.images = sent;
            message.snippet = snippet;
            self.conversation.save_times();
        }
        let to_agent = if show {
            commands::expand(&project, &to_agent).unwrap_or(to_agent)
        } else {
            to_agent
        };
        // Los mods de «send» pueden reescribir o frenar lo que escribió el usuario.
        if show {
            let context = mods::Context {
                project: &project,
                agent: agent.command(),
                mode: self.mode.id(),
                session: self.conversation.session.as_deref(),
                text: &to_agent,
                reply: "",
            };
            if let Some(receive) = mods::run(mods::Event::Send, &context, self.wake.clone()) {
                self.conversation.running = true;
                self.scripts.push(Running {
                    tab: self.id,
                    receive,
                    then: Then::PreSend {
                        text: to_agent,
                        images,
                    },
                });
                return;
            }
        }
        self.dispatch(to_agent, images);
    }

    /// Manda el mensaje al agente; las menciones se resuelven aquí.
    fn dispatch(&mut self, text: String, images: Vec<PathBuf>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let agent = self.conversation.agent;
        let Some(executable) = executable(agent) else {
            let missing = tv("m.ag.notFound", &[("command", agent.command())]);
            self.conversation.add(Role::Error, missing);
            return;
        };
        self.last_run += 1;
        self.run = self.last_run;
        let params = json!({
            "run": self.run,
            "images": images,
            "agent": agent.command(),
            "executable": executable,
            "project": project,
            "text": mentions::expand(&project, &text),
            "session": self.conversation.session,
            "mode": self.mode.id(),
            "model": self.model().map(|m| m.value.clone()),
            "effort": self.effort(),
            "thinking": self.model().is_some_and(|m| m.thinking),
            "allow": allowed(&project),
            "suggestions": prefs::chat_suggestions(),
            "texts": (agent == Agent::OpenCode).then(connect_texts),
            "readable": (agent == Agent::OpenCode).then(|| mentions::readable_dirs(&project)),
        });
        match self.request("chatSend", params) {
            Ok(id) => {
                let tab = self.id;
                self.pending.insert(id, Waiting::Send(tab));
                self.conversation.running = true;
            }
            Err(e) => {
                self.conversation.add(Role::Error, e);
            }
        }
    }

    fn tell(&mut self, method: &str, mut params: Value) {
        params["run"] = self.tabs[self.current].run.into();
        if let Some(client) = &mut self.client {
            client.request(method, params);
        }
    }

    /// Corta la respuesta; lo que estaba en cola no se envía.
    pub fn stop(&mut self) {
        self.queue.clear();
        if self.conversation.running {
            self.tell("chatCancel", json!({}));
        }
    }

    pub fn answer(&mut self, id: &str, allow: bool, always: bool) {
        let Some(at) = self
            .conversation
            .permissions
            .iter()
            .position(|p| p.id == id)
        else {
            return;
        };
        let permission = self.conversation.permissions.remove(at);
        if allow
            && always
            && let Some(project) = &self.project
        {
            allow_always(project, &permission.tool);
        }
        self.tell(
            "chatAnswer",
            json!({ "id": id, "allow": allow, "always": always }),
        );
    }

    /// `None` si se omiten las preguntas.
    pub fn reply(&mut self, id: &str, answers: Option<Map<String, Value>>) {
        self.conversation.asks.retain(|a| a.id != id);
        self.tell("chatReply", json!({ "id": id, "answers": answers }));
    }

    pub fn plan_reply(&mut self, id: &str, answer: PlanAnswer) {
        self.conversation.plans.retain(|p| p.id != id);
        let (decision, feedback) = match answer {
            PlanAnswer::Approve => ("approve", String::new()),
            PlanAnswer::ApproveEdits => ("approve-edits", String::new()),
            PlanAnswer::Revise(feedback) => ("revise", feedback),
        };
        self.tell(
            "chatPlanReply",
            json!({ "id": id, "decision": decision, "feedback": feedback }),
        );
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    fn position(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Hace algo con otra conversación y vuelve a la que estaba delante.
    pub fn with<R>(&mut self, id: u64, act: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let at = self.position(id)?;
        let front = std::mem::replace(&mut self.current, at);
        let result = act(self);
        self.current = front.min(self.tabs.len() - 1);
        Some(result)
    }

    fn push(&mut self, agent: Agent, mode: Mode) -> u64 {
        self.last_id += 1;
        self.tabs.push(Tab {
            id: self.last_id,
            conversation: Conversation::new(agent),
            mode,
            ..Tab::default()
        });
        self.last_id
    }

    /// Trae delante una abierta.
    pub fn switch(&mut self, id: u64) {
        if let Some(at) = self.position(id) {
            self.current = at;
        }
    }

    /// Otra conversación; las demás siguen abiertas. Si hay una vacía, se aprovecha: no salen en la
    /// lista, así que no puede quedar ninguna suelta.
    pub fn new_session(&mut self, agent: Agent) {
        if !self.blank()
            && let Some(id) = self.tabs.iter().find(|t| t.blank()).map(|t| t.id)
        {
            self.switch(id);
        }
        if self.blank() {
            self.clear_asides();
            self.aside_open = false;
            self.conversation = Conversation::new(agent);
            return;
        }
        let id = self.push(agent, self.mode);
        self.switch(id);
    }

    /// Cierra una conversación (y corta su respuesta). Siempre queda alguna.
    pub fn close(&mut self, id: u64) {
        let Some(at) = self.position(id) else {
            return;
        };
        self.with(id, |chat| {
            chat.stop();
            chat.cancel_aside();
        });
        let front = self.id;
        let agent = self.tabs[at].conversation.agent;
        let mode = self.tabs[at].mode;
        self.tabs.remove(at);
        if self.tabs.is_empty() {
            self.push(agent, mode);
        }
        // La que se ve delante sigue siendo la misma; si era la cerrada, la vecina.
        self.current = self
            .position(front)
            .unwrap_or_else(|| at.min(self.tabs.len() - 1));
    }

    /// Cierra todas: al cambiar de proyecto.
    fn reset(&mut self) {
        self.scripts.clear();
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        for id in ids {
            self.with(id, |chat| {
                chat.stop();
                chat.cancel_aside();
            });
        }
        let (agent, mode) = (self.conversation.agent, self.mode);
        self.tabs.clear();
        self.current = 0;
        self.push(agent, mode);
    }

    /// «/usage»: añade a la conversación lo que lleva gastado.
    pub fn show_usage(&mut self) {
        let spent = self.conversation.spent;
        let total = spent.input + spent.output + spent.cache_read + spent.cache_write;
        let text = if total == 0 {
            t("chat.usageNone").to_owned()
        } else {
            let read = spent.input + spent.cache_read + spent.cache_write;
            let cache = (spent.cache_read * 100).checked_div(read).unwrap_or(0);
            let cost = if spent.cost > 0.0 {
                format!("${:.2}", spent.cost)
            } else {
                "—".to_owned()
            };
            tv(
                "chat.usageReport",
                &[
                    ("cost", &cost),
                    ("input", &tokens(spent.input)),
                    ("output", &tokens(spent.output)),
                    ("cache", &cache.to_string()),
                ],
            )
        };
        self.conversation.add(Role::Assistant, text);
    }

    /// Los servidores MCP que mostró la última consulta.
    pub fn mcp_servers(&self) -> &[McpServer] {
        &self.mcp
    }

    pub fn mcp_busy(&self) -> bool {
        self.mcp_busy
    }

    /// Solo OpenCode mantiene vivos sus servidores: los demás los arrancan en cada mensaje.
    pub fn mcp_can_toggle(&self) -> bool {
        self.conversation.agent == Agent::OpenCode
    }

    /// Pide los servidores MCP del agente. `action` es `list`, `restart`, `connect` o `disconnect`;
    /// con `server` solo toca ese.
    pub fn mcp_request(&mut self, action: &str, server: Option<&str>) {
        let agent = self.conversation.agent;
        let params = json!({
            "agent": agent.command(),
            "executable": executable(agent),
            "project": self.project,
            "action": action,
            "server": server,
        });
        match self.request("chatMcp", params) {
            Ok(id) => {
                let tab = self.id;
                self.pending.insert(id, Waiting::Mcp(tab));
                self.mcp_busy = true;
            }
            Err(e) => {
                self.conversation.add(Role::Error, e);
            }
        }
    }

    /// Vacía la conversación de delante.
    pub fn clear(&mut self) {
        self.stop();
        self.clear_asides();
        self.aside_open = false;
        self.run = 0;
        self.conversation = Conversation::new(self.conversation.agent);
    }

    /// Retoma una sesión guardada de Claude, Codex u OpenCode: se ve y los mensajes siguientes la continúan.
    /// `file` es donde está guardada.
    pub fn resume(&mut self, agent: Agent, session: &str, file: &Path) {
        let open = self
            .tabs
            .iter()
            .find(|t| t.conversation.session.as_deref() == Some(session));
        if let Some(id) = open.map(|t| t.id) {
            self.switch(id);
            return;
        }
        self.new_session(agent);
        self.conversation.session = Some(session.to_owned());
        let params = json!({
            "session": session,
            "project": self.project,
            "agent": agent.command(),
            "file": file,
        });
        match self.request("chatHistory", params) {
            Ok(id) => {
                let tab = self.id;
                self.pending.insert(id, Waiting::History(tab));
            }
            Err(e) => {
                self.conversation.add(Role::Error, e);
            }
        }
    }

    pub fn take_touched(&mut self) -> bool {
        std::mem::take(&mut self.touched)
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/mod.rs"]
mod tests;
