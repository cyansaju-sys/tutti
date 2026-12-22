//! Reparto de tareas entre agentes: el `Hub` une el servidor MCP «tutti» con las terminales
//! abiertas, sigue las tareas y entrega los avisos. La interfaz le dice qué agentes hay y abre los
//! que él pide.

mod assign;
pub mod bridge;
pub mod launch;
mod models;
mod notes;
pub mod plan;
pub mod power_create;
pub mod powers;
pub mod role_edit;
pub mod role_graph;
mod server;
pub mod session;
mod tasks;
mod view;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use assign::{Candidate, Difficulty};
use launch::{Entry, Launch};
use plan::Plan;
use session::Session;
pub use tasks::Status;
use tasks::{BUSY_SECONDS, Report, ReportStatus, Seen, Task, one_line};
pub use view::{Attention, Mark, TaskInfo, View};

use crate::functions::ai::agents::{self, Agent};
use crate::functions::{mcp, system::storage};
use crate::i18n::tv;

/// Cada cuánto se siguen las tareas y se entregan los avisos.
const TICK: Duration = Duration::from_secs(2);
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
/// Filas que se miran para saber si pide permiso.
const INPUT_ROWS: usize = 40;
/// Si el usuario tecleó en el panel hace menos, no se le escribe encima.
const TYPING_QUIET_SECONDS: f64 = 10.0;
/// Si el agente sigue ocupado tanto tiempo, el aviso se entrega igualmente.
const PATIENCE: Duration = Duration::from_secs(60);
const DEFAULT_PARALLEL: u64 = 4;
const MAX_TASKS: usize = 100;
const MAX_PLANS: usize = 10;
const NO_ROOM: &str = "No se reparte ahora";
const ONLY_OPEN: &str = "Solo los agentes abiertos en la app pueden usar esta herramienta.";

/// La respuesta de una herramienta: `Err` se marca como error para el agente.
type Reply = Result<Value, Value>;
type Wake = Arc<dyn Fn() + Send + Sync>;

fn ok(text: impl Into<Value>) -> Reply {
    Ok(text.into())
}

fn fail(text: impl Into<Value>) -> Reply {
    Err(text.into())
}

/// Lo que se pide a la interfaz: abrir un agente en su panel. Contesta con su id o el motivo.
pub struct OpenRequest {
    pub agent: Agent,
    pub cwd: PathBuf,
    pub prompt: String,
    pub reply: Sender<Result<String, String>>,
}

#[derive(Clone)]
struct Pane {
    id: String,
    name: String,
    command: String,
    cwd: PathBuf,
    parent: Option<String>,
    session: Session,
}

impl Pane {
    fn busy(&self) -> bool {
        self.session.idle_seconds() < BUSY_SECONDS
    }
}

#[derive(Default)]
struct State {
    /// En el orden en que se abrieron: el primero es el líder.
    panes: Vec<Pane>,
    tasks: Vec<Task>,
    plans: Vec<Plan>,
    plan_count: u64,
    task_count: u64,
    /// Avisos pendientes de cada agente y desde cuándo esperan.
    inbox: HashMap<String, (Instant, Vec<String>)>,
    /// Agentes que han hablado con el servidor.
    connected: HashSet<String>,
    requests: Vec<OpenRequest>,
    /// Avisos para el usuario.
    notices: Vec<String>,
    /// El líder que eligió el usuario.
    chosen: Option<String>,
    /// Agentes parados esperando al usuario y la última pregunta de la que se avisó.
    asking: HashSet<String>,
    told: HashMap<String, String>,
    attention: Vec<Attention>,
}

impl State {
    fn pane(&self, id: &str) -> Option<&Pane> {
        self.panes.iter().find(|p| p.id == id)
    }

    fn latest_task(&mut self, agent_id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().rev().find(|t| t.agent_id == agent_id)
    }

    /// El que eligió el usuario si sigue abierto; si no, el agente abierto más antiguo.
    fn leader(&self) -> Option<&Pane> {
        let chosen = self.chosen.as_deref().and_then(|id| self.pane(id));
        chosen.or_else(|| self.panes.first())
    }

    /// Deja un aviso; si quien lo esperaba se cerró, lo recibe el líder.
    fn notify(&mut self, agent_id: &str, text: String) {
        let target = match (self.pane(agent_id), self.leader()) {
            (Some(pane), _) => pane.id.clone(),
            (None, Some(leader)) => leader.id.clone(),
            (None, None) => return,
        };
        let entry = self
            .inbox
            .entry(target)
            .or_insert_with(|| (Instant::now(), Vec::new()));
        entry.1.push(text);
    }

    fn status(&mut self, index: usize) -> Status {
        let task = &mut self.tasks[index];
        let seen = self
            .panes
            .iter()
            .find(|p| p.id == task.agent_id)
            .map(|p| Seen {
                idle: p.session.idle_seconds(),
                awaiting_input: launch::awaiting_input(&p.session.screen_text(INPUT_ROWS)),
                connected: self.connected.contains(&p.id),
            });
        task.status(seen)
    }

    /// Si dar trabajo a `agent_id` supera los que pueden trabajar a la vez, el motivo.
    fn over_limit(&mut self, agent_id: Option<&str>, max: u64) -> Option<String> {
        let mut working = HashSet::new();
        for i in 0..self.tasks.len() {
            let status = self.status(i);
            if matches!(
                status,
                Status::Working | Status::NeedsInput | Status::Blocked
            ) {
                working.insert(self.tasks[i].agent_id.clone());
            }
        }
        let busy_already = agent_id.is_some_and(|id| working.contains(id));
        (max > 0 && !busy_already && working.len() as u64 >= max).then(|| {
            format!(
                "ya hay {} agentes trabajando a la vez (límite {max}, ajuste max_parallel_agents)",
                working.len()
            )
        })
    }
}

/// Cuántos pueden trabajar a la vez en tareas repartidas (0 = sin límite).
fn max_parallel() -> u64 {
    storage::setting("max_parallel_agents")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_PARALLEL)
}

/// «Claude Code · proyecto» → «Claude Code».
fn label(name: &str) -> &str {
    name.split(" · ").next().unwrap_or(name)
}

/// El proyecto que contiene la carpeta: el más profundo de los conocidos, la raíz de git o ella.
fn project_root(cwd: &Path) -> PathBuf {
    let mut known = storage::recent_projects();
    known.extend(storage::last_project());
    if let Some(root) = known
        .into_iter()
        .filter(|p| cwd.starts_with(p))
        .max_by_key(|p| p.components().count())
    {
        return root;
    }
    crate::functions::system::bundle::quiet(&mut std::process::Command::new("git"))
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or_else(|| cwd.to_path_buf())
}

fn matches_agent(agent: &Agent, wanted: &str) -> bool {
    agent.command.eq_ignore_ascii_case(wanted) || agent.name.eq_ignore_ascii_case(wanted)
}

/// Una tarea que se quiere repartir.
#[derive(Default)]
struct Delegation {
    target: String,
    task: String,
    new_instance: bool,
    difficulty: Option<Difficulty>,
    force: bool,
    model: Option<String>,
}

struct Delegated {
    agent_id: String,
    message: String,
}

struct Inner {
    state: Mutex<State>,
    /// Lo último que se preparó para la interfaz.
    view: Mutex<Arc<View>>,
    token: String,
    port: u16,
    wake: Wake,
}

/// Escribe la tarea en la terminal de un agente que no la admite como argumento, cuando ya está
/// listo, y reintenta si no se ve que llegara. `alive` dice si sigue abierto.
pub fn type_task(
    session: Session,
    command: &str,
    task: &str,
    alive: impl Fn() -> bool + Send + 'static,
) {
    if launch::prompt_args(command, task).is_some() {
        return;
    }
    let task = task.to_owned();
    std::thread::spawn(move || {
        const MIN_ANSWER_ROWS: usize = 4;
        let deadline = Instant::now() + Duration::from_secs(90);
        let (mut sent, mut rows_at_send) = (0, 0);
        while Instant::now() < deadline && alive() {
            std::thread::sleep(Duration::from_secs(1));
            let screen = session.screen_text(100_000);
            let wait = if sent == 0 { 2.0 } else { 4.0 };
            if screen.is_empty() || session.idle_seconds() < wait {
                continue;
            }
            let rows = screen.lines().count();
            // Llegó, o la atendió aunque la pantalla no la muestre («[Pasted text]»).
            if sent > 0
                && (launch::task_shown(&screen, &task) || rows > rows_at_send + MIN_ANSWER_ROWS)
            {
                return;
            }
            if sent > 2 {
                return;
            }
            session.send_prompt(&task);
            rows_at_send = rows;
            sent += 1;
        }
    });
}

#[derive(Clone)]
pub struct Hub(Arc<Inner>);

impl Hub {
    /// Arranca el servidor; `None` si está desactivado (`"orchestration": false`) o no se puede.
    /// `wake` despierta la interfaz cuando hay algo que recoger.
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        if !launch::enabled() {
            return None;
        }
        let hub = Self::listen(Arc::new(wake))?;
        let weak = Arc::downgrade(&hub.0);
        std::thread::spawn(move || {
            // Ejecutar OpenCode tarda: se mira aquí y no al abrirlo.
            if let Some(a) = agents::detect().iter().find(|a| a.command == "opencode") {
                launch::read_opencode_major(&a.path);
            }
            while let Some(inner) = weak.upgrade() {
                Hub(inner).tick();
                std::thread::sleep(TICK);
            }
        });
        Some(hub)
    }

    fn listen(wake: Wake) -> Option<Self> {
        let mut secret = [0u8; 24];
        getrandom::fill(&mut secret).ok()?;
        let token = secret.iter().map(|b| format!("{b:02x}")).collect();
        let (listener, port) = server::listen().ok()?;
        let hub = Self(Arc::new(Inner {
            state: Mutex::default(),
            view: Mutex::default(),
            token,
            port,
            wake,
        }));
        server::serve(hub.clone(), listener);
        Some(hub)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Un fallo de una herramienta no debe dejar el reparto inservible.
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn token(&self) -> &str {
        &self.0.token
    }

    fn entry(&self, id: &str) -> Entry {
        Entry {
            url: format!("http://127.0.0.1:{}/mcp/{id}", self.0.port),
            token: self.0.token.clone(),
        }
    }

    /// Cómo abrir el agente que tendrá ese id. `prompt` es su tarea inicial.
    pub fn launch(&self, id: &str, agent: &Agent, prompt: Option<&str>, cwd: &Path) -> Launch {
        let prepared = match agent.command.as_str() {
            "agy" => launch::ensure_agy_bridge(),
            "codex" => launch::drop_codex_bridge_copy(&mcp::codex_config()),
            _ => Ok(()),
        };
        if let Err(error) = prepared {
            self.state().notices.push(error);
        }
        launch::build(
            &agent.command,
            Some(&self.entry(id)),
            prompt,
            &agent.args,
            launch::opencode_major(),
            Some(cwd),
        )
    }

    /// Un agente ya está abierto en su panel.
    pub fn register(&self, id: &str, agent: &Agent, cwd: &Path, session: Session) {
        self.state().panes.push(Pane {
            id: id.to_owned(),
            name: agent.name.clone(),
            command: agent.command.clone(),
            cwd: cwd.to_path_buf(),
            parent: None,
            session,
        });
    }

    pub fn unregister(&self, id: &str) {
        let mut state = self.state();
        state.panes.retain(|p| p.id != id);
        state.inbox.remove(id);
        state.connected.remove(id);
        state.asking.remove(id);
        state.told.remove(id);
    }

    /// La tarea de un agente que no la acepta como argumento: se le escribe cuando su interfaz
    /// está lista y, si no aparece en pantalla, se repite (dos veces como mucho).
    pub fn deliver(&self, id: &str, command: &str, task: &str) {
        let Some(session) = self.state().pane(id).map(|p| p.session.clone()) else {
            return;
        };
        let (hub, id) = (self.clone(), id.to_owned());
        type_task(session, command, task, move || {
            hub.state().pane(&id).is_some()
        });
    }

    pub fn take_requests(&self) -> Vec<OpenRequest> {
        std::mem::take(&mut self.state().requests)
    }

    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut self.state().notices)
    }

    fn toast(&self, text: String) {
        self.state().notices.push(text);
        (self.0.wake)();
    }

    fn seen(&self, caller: &str) {
        let mut state = self.state();
        if state.pane(caller).is_some() {
            state.connected.insert(caller.to_owned());
        }
    }

    fn me(&self, caller: &str) -> Result<Pane, Value> {
        self.state()
            .pane(caller)
            .cloned()
            .ok_or_else(|| ONLY_OPEN.into())
    }

    fn call(&self, name: &str, args: &Value, caller: &str) -> Reply {
        let text = |key: &str| args[key].as_str().unwrap_or_default().trim().to_owned();
        let required = |key: &str| {
            Some(text(key))
                .filter(|v| !v.is_empty())
                .ok_or_else(|| Value::from(format!("Falta `{key}`.")))
        };
        let number = |key: &str| args[key].as_u64().filter(|&n| n > 0);
        let lines = number("lines").unwrap_or(80) as usize;
        match name {
            "list_agents" => Ok(self.list_agents(caller)),
            "list_roles" => self.list_roles(caller),
            "list_powers" => {
                let me = self.me(caller)?;
                let found = powers::list(&project_root(&me.cwd));
                ok(json!({ "powers": powers::summaries(&found, &text("task")) }))
            }
            "use_power" => {
                let name = required("name")?;
                let me = self.me(caller)?;
                powers::guide(&project_root(&me.cwd), &name).map_err(Value::from)
            }
            "assign_roles" => self.assign_roles(caller, &args["tasks"]),
            "roles_status" => self.roles_status(caller),
            "delegate_task" => self.delegate_task(caller, args),
            "report_done" => self.report_done(caller, args),
            "ask_leader" => self.ask_leader(caller, &required("question")?),
            "answer_agent" => self.answer_agent(caller, &text("agent_id"), &required("answer")?),
            "post_note" => {
                let note = required("text")?;
                let me = self.me(caller)?;
                let author = format!("{} ({})", label(&me.name), me.id);
                notes::append(&project_root(&me.cwd), &author, &note)
                    .map_err(|e| format!("No se pudo escribir la nota: {e}"))?;
                ok("Nota guardada en la pizarra: los demás la verán con read_notes.")
            }
            "read_notes" => {
                let me = self.me(caller)?;
                let limit = number("limit").unwrap_or(30).min(200) as usize;
                let list = notes::read(&project_root(&me.cwd), limit);
                if list.is_empty() {
                    ok("Aún no hay notas en la pizarra del proyecto.")
                } else {
                    ok(json!({ "notes": list }))
                }
            }
            "get_updates" => match self.state().inbox.remove(caller) {
                Some((_, list)) => ok(json!({ "updates": list })),
                None => ok("No tienes avisos pendientes."),
            },
            "wait_agent" => self.wait_agent(
                &text("agent_id"),
                Duration::from_secs(number("timeout_seconds").unwrap_or(120).min(600)),
                number("quiet_seconds").unwrap_or(5).max(2) as f64,
                lines,
            ),
            "read_agent_output" => self
                .output(&text("agent_id"), lines)
                .ok_or_else(|| "No existe ese agente.".into()),
            _ => fail(format!("Herramienta desconocida: {name}")),
        }
    }

    /// Lo que hay para ofrecerle a un agente según la carpeta de Tutti de su proyecto: lo que no
    /// existe no se lista.
    fn features(&self, caller: &str) -> server::Features {
        let cwd = self.state().pane(caller).map(|p| p.cwd.clone());
        let project = cwd.map(|cwd| project_root(&cwd));
        server::Features {
            // La pizarra la crea quien deja la primera nota: la decide su ajuste.
            notes: server::notes_enabled(),
            roles: project.as_ref().is_some_and(|p| !plan::roles(p).is_empty()),
            powers: project
                .as_ref()
                .is_some_and(|p| !powers::list(p).is_empty()),
        }
    }

    fn list_agents(&self, caller: &str) -> Value {
        let (panes, leader) = {
            let state = self.state();
            (state.panes.clone(), state.leader().cloned())
        };
        let leader = leader.as_ref();
        let installed = agents::detect();
        let exe = |command: &str| {
            installed
                .iter()
                .find(|a| a.command == command)
                .map(|a| a.path.as_path())
        };
        let open: Vec<Value> = panes
            .iter()
            .map(|p| {
                let model = models::current(&p.command, &p.cwd);
                let (tier, known) = assign::tier(model.as_deref());
                let role = if leader.is_some_and(|l| l.id == p.id) {
                    "líder".to_owned()
                } else if let Some(parent) = &p.parent {
                    format!("sub-agente de {parent}")
                } else {
                    "trabajador".to_owned()
                };
                json!({
                    "id": p.id, "agent": p.name, "command": p.command,
                    "model": model.as_deref().unwrap_or("desconocido"), "tier": tier.id(),
                    "model_recognized": known, "role": role,
                    "status": if p.busy() { "ocupado" } else { "libre" }, "project": p.cwd,
                    "track_record": assign::track_record(&p.command, model.as_deref()),
                    "available_models": models::available(&p.command, exe(&p.command)),
                })
            })
            .collect();
        let others: Vec<Value> = installed
            .iter()
            .map(|a| {
                let model = leader.and_then(|l| models::current(&a.command, &l.cwd));
                let tier = assign::tier(model.as_deref()).0;
                json!({
                    "agent": a.name, "command": a.command,
                    "last_model": model.as_deref().unwrap_or("desconocido"), "tier": tier.id(),
                    "can_handle": assign::capable_for(tier),
                    "available_models": models::available(&a.command, Some(&a.path)),
                    "track_record": assign::track_record(&a.command, model.as_deref()),
                })
            })
            .collect();
        json!({ "open_agents": open, "installed_agents": others,
            "you_are": caller, "lead": leader.map(|l| &l.id) })
    }

    /// A quién se le puede dar trabajo: los abiertos (menos quien pide y el líder) y los
    /// instalados por abrir.
    fn candidates(&self, caller: &Pane, installed: &[Agent]) -> Vec<Candidate> {
        let (panes, leader) = {
            let state = self.state();
            (state.panes.clone(), state.leader().map(|p| p.id.clone()))
        };
        let candidate = |id: Option<&str>, name: &str, command: &str, cwd: &Path, busy: bool| {
            let model = models::current(command, cwd);
            Candidate {
                id: id.map(str::to_owned),
                name: name.to_owned(),
                command: command.to_owned(),
                tier: assign::tier(model.as_deref()).0,
                busy,
                history: assign::track_record(command, model.as_deref()),
            }
        };
        let open = panes
            .iter()
            .filter(|p| Some(&p.id) != leader.as_ref() && p.id != caller.id)
            .map(|p| candidate(Some(&p.id), &p.name, &p.command, &p.cwd, p.busy()));
        let new = installed
            .iter()
            .map(|a| candidate(None, &a.name, &a.command, &caller.cwd, false));
        open.chain(new).collect()
    }

    fn delegate_task(&self, caller: &str, args: &Value) -> Reply {
        let text = |key: &str| {
            args[key]
                .as_str()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let task = text("task");
        let agent = text("agent");
        let difficulty = text("difficulty");
        let Some(task) = task.filter(|_| agent.is_some() || difficulty.is_some()) else {
            return fail("Faltan `task` y `agent` (o `difficulty` para que la app elija).");
        };
        let difficulty = match difficulty {
            Some(id) => Some(
                Difficulty::from_id(&id)
                    .ok_or_else(|| Value::from("`difficulty` debe ser easy, medium o hard."))?,
            ),
            None => None,
        };
        let done = self.delegate(
            caller,
            Delegation {
                target: agent.unwrap_or_else(|| "auto".into()),
                task,
                new_instance: args["new_instance"] == json!(true),
                difficulty,
                force: args["force"] == json!(true),
                model: text("model"),
            },
        )?;
        ok(json!({ "agent_id": done.agent_id, "message": done.message }))
    }

    fn delegate(&self, caller: &str, mut wanted: Delegation) -> Result<Delegated, Value> {
        let me = self.me(caller)?;
        let installed = agents::detect();
        let mut assigned = String::new();
        if let Some(difficulty) = wanted.difficulty {
            let list = self.candidates(&me, &installed);
            let (best, reason) = assign::pick(&list, difficulty);
            if wanted.target.eq_ignore_ascii_case("auto") {
                let Some(best) = best else {
                    return Err(format!("No se pudo asignar: {reason}.").into());
                };
                wanted.target = best.id.clone().unwrap_or_else(|| best.command.clone());
                assigned = format!("Asignado a {}: {reason}. ", best.label());
            } else if !wanted.force {
                let target = wanted.target.to_lowercase();
                let asked = list
                    .iter()
                    .find(|c| c.id.as_deref() == Some(wanted.target.as_str()))
                    .or_else(|| {
                        list.iter().find(|c| {
                            c.id.is_none()
                                && (c.command.to_lowercase() == target
                                    || c.name.to_lowercase() == target)
                        })
                    });
                if let Some(asked) = asked.filter(|c| c.tier < difficulty.required()) {
                    let other = match best.filter(|b| *b != asked) {
                        Some(b) => format!(
                            "Mejor opción: {} ({reason}). Vuelve a llamar con ese agente, con agent \"auto\", o con force=true para mantener {}.",
                            b.label(),
                            asked.label()
                        ),
                        None => "Usa force=true para mantenerlo igualmente.".to_owned(),
                    };
                    return Err(format!(
                        "{} es de nivel {} y la tarea es {}. {other}",
                        asked.label(),
                        asked.tier.id(),
                        difficulty.id()
                    )
                    .into());
                }
            }
        }
        if wanted.target == caller {
            return Err("No puedes delegarte una tarea a ti mismo.".into());
        }
        let max = max_parallel();
        let panes = {
            let mut state = self.state();
            let open = state.pane(&wanted.target).map(|p| p.id.clone());
            if let Some(full) = state.over_limit(open.as_deref(), max) {
                return Err(format!("{NO_ROOM}: {full}. Espera a que termine alguno (te aviso con «[Tutti]»), hazla tú o dásela a uno que ya esté trabajando.").into());
            }
            state.panes.clone()
        };
        let unknown = |target: &str| {
            Value::from(format!(
                "No conozco el agente '{target}'. Usa list_agents para ver los disponibles."
            ))
        };

        // El modelo pedido: que el agente lo ofrezca y se pueda fijar al arrancar.
        let mut model_args = Vec::new();
        if let Some(model) = wanted.model.clone() {
            let open = panes.iter().find(|p| p.id == wanted.target);
            let command = open
                .map(|p| p.command.clone())
                .or_else(|| {
                    installed
                        .iter()
                        .find(|a| matches_agent(a, &wanted.target))
                        .map(|a| a.command.clone())
                })
                .ok_or_else(|| unknown(&wanted.target))?;
            let Some(flag) = models::flag(&command) else {
                return Err(format!("{command} no permite elegir el modelo al abrirlo desde aquí. Cámbialo a mano en su panel o pide otro agente (con model: {}).", models::FLAGGED.join(", ")).into());
            };
            let exe = installed.iter().find(|a| a.command == command);
            let offered = models::available_ids(&command, exe.map(|a| a.path.as_path()));
            if !offered.is_empty() && !offered.contains(&model) {
                return Err(format!(
                    "{command} no ofrece el modelo '{model}'. Disponibles: {}.",
                    offered.join(", ")
                )
                .into());
            }
            model_args = vec![flag.to_owned(), model.clone()];
            let already = open.is_some_and(|p| {
                models::current(&command, &p.cwd).is_some_and(|m| m.contains(&model))
            });
            if already {
                model_args.clear();
            } else {
                if open.is_some() {
                    wanted.target = command;
                }
                wanted.new_instance = true;
            }
        }

        let mut pane = panes.iter().find(|p| p.id == wanted.target).cloned();
        if pane.is_none() {
            let agent = installed
                .iter()
                .find(|a| matches_agent(a, &wanted.target))
                .ok_or_else(|| unknown(&wanted.target))?;
            if !wanted.new_instance {
                // Uno libre del mismo tipo, que no sea quien pide ni el líder.
                let leader = self.state().leader().map(|p| p.id.clone());
                pane = panes
                    .iter()
                    .filter(|p| Some(&p.id) != leader.as_ref())
                    .find(|p| p.id != caller && p.command == agent.command && !p.busy())
                    .cloned();
            }
            if pane.is_none() {
                let mut agent = agent.clone();
                agent.args.extend(model_args);
                let id = self.open_pane(&me, agent.clone(), &wanted.task)?;
                self.record(&me, &id, &agent.name, &agent.command, &wanted);
                self.toast(tv(
                    "m.hub.opened",
                    &[("leader", label(&me.name)), ("agent", &agent.name)],
                ));
                let model = wanted
                    .model
                    .map(|m| format!(" con el modelo {m}"))
                    .unwrap_or_default();
                let message = format!(
                    "{assigned}Abrí {}{model} en su propio panel con la tarea. Usa wait_agent para esperar su resultado.",
                    agent.name
                );
                return Ok(Delegated {
                    agent_id: id,
                    message,
                });
            }
        }
        let Some(pane) = pane else {
            return Err(unknown(&wanted.target));
        };
        pane.session.send_prompt(&wanted.task);
        self.record(&me, &pane.id, &pane.name, &pane.command, &wanted);
        self.toast(tv(
            "m.hub.delegated",
            &[("leader", label(&me.name)), ("agent", label(&pane.name))],
        ));
        Ok(Delegated {
            agent_id: pane.id,
            message: format!("{assigned}Tarea enviada. Usa wait_agent para esperar su resultado."),
        })
    }

    /// Pide a la interfaz un panel con ese agente y su tarea, y espera su id.
    fn open_pane(&self, caller: &Pane, agent: Agent, task: &str) -> Result<String, Value> {
        let (reply, answer) = channel();
        let name = agent.name.clone();
        self.state().requests.push(OpenRequest {
            agent,
            cwd: caller.cwd.clone(),
            prompt: task.to_owned(),
            reply,
        });
        (self.0.wake)();
        let id = match answer.recv_timeout(OPEN_TIMEOUT) {
            Ok(Ok(id)) => id,
            Ok(Err(e)) => return Err(format!("No se pudo abrir {name}: {e}").into()),
            Err(_) => return Err(format!("No se pudo abrir {name}: no arrancó a tiempo.").into()),
        };
        if let Some(pane) = self.state().panes.iter_mut().find(|p| p.id == id) {
            pane.parent = Some(caller.id.clone());
        }
        Ok(id)
    }

    fn record(
        &self,
        caller: &Pane,
        agent_id: &str,
        agent: &str,
        command: &str,
        wanted: &Delegation,
    ) {
        let mut state = self.state();
        let now = Instant::now();
        // Si se reutiliza el agente, la anterior ya acabó.
        for t in state.tasks.iter_mut().filter(|t| t.agent_id == agent_id) {
            t.ended.get_or_insert(now);
        }
        state.task_count += 1;
        let id = state.task_count;
        state.tasks.push(Task {
            id,
            agent_id: agent_id.to_owned(),
            agent: agent.to_owned(),
            command: command.to_owned(),
            caller: caller.id.clone(),
            caller_name: label(&caller.name).to_owned(),
            cwd: caller.cwd.clone(),
            task: wanted.task.clone(),
            model: wanted.model.clone(),
            difficulty: wanted.difficulty,
            started: now,
            ended: None,
            report: None,
            asking: None,
            notified: false,
            nudged: false,
            asked_input: false,
            slow_noted: false,
            scored: false,
        });
        let extra = state.tasks.len().saturating_sub(MAX_TASKS);
        state.tasks.drain(..extra);
    }

    fn report_done(&self, caller: &str, args: &Value) -> Reply {
        let status = match args["status"].as_str() {
            Some("done") => ReportStatus::Done,
            Some("blocked") => ReportStatus::Blocked,
            Some("failed") => ReportStatus::Failed,
            _ => return fail("`status` debe ser done, blocked o failed."),
        };
        let summary = args["summary"].as_str().unwrap_or_default().trim();
        if summary.is_empty() {
            return fail("Falta `summary`: di qué hiciste (o qué necesitas, o por qué falló).");
        }
        let files = args["files_changed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_str().map(str::trim).filter(|f| !f.is_empty()))
            .map(str::to_owned)
            .collect();
        let mut state = self.state();
        // La pendiente más reciente; si ya avisó de todas, se actualiza la última.
        let index = state
            .tasks
            .iter()
            .rposition(|t| t.agent_id == caller && t.report.is_none())
            .or_else(|| state.tasks.iter().rposition(|t| t.agent_id == caller));
        let Some(index) = index else {
            return ok(
                "No hace falta: nadie te pasó una tarea con delegate_task, así que no hay a quién avisar. Si la tarea te la dio el usuario, contéstale a él directamente.",
            );
        };
        let task = &mut state.tasks[index];
        task.report = Some(Report {
            status,
            summary: summary.to_owned(),
            files,
        });
        task.ended = Some(Instant::now());
        // Aunque ya se avisara por el silencio, ahora llega el resumen.
        task.notified = false;
        ok(if status == ReportStatus::Blocked {
            "Recibido: la app avisa a quien te pasó la tarea. Espera su respuesta."
        } else {
            "Recibido: la app avisa a quien te pasó la tarea."
        })
    }

    fn ask_leader(&self, caller: &str, question: &str) -> Reply {
        let mut state = self.state();
        let Some(task) = state
            .tasks
            .iter_mut()
            .rev()
            .find(|t| t.agent_id == caller && t.report.is_none())
        else {
            return fail(
                "ask_leader es para preguntar a quien te pasó una tarea, y no tienes ninguna pendiente. Si la tarea te la dio el usuario, pregúntale a él directamente.",
            );
        };
        task.asking = Some((question.to_owned(), Instant::now()));
        let note = format!(
            "[Tutti] {} ({caller}) pregunta sobre la tarea «{}»:\n{question}\nContéstale con answer_agent(agent_id: \"{caller}\", answer: ...).",
            task.agent,
            one_line(&task.task, 80)
        );
        let (leader, agent) = (task.caller.clone(), task.agent.clone());
        state.notify(&leader, note);
        drop(state);
        self.toast(tv("m.hub.asked", &[("agent", label(&agent))]));
        ok(
            "Pregunta enviada. Espera sin seguir con lo que dependa de ella: la respuesta te llegará escrita como «[Tutti] Respuesta…».",
        )
    }

    fn answer_agent(&self, caller: &str, agent_id: &str, answer: &str) -> Reply {
        let mut state = self.state();
        let Some(session) = state.pane(agent_id).map(|p| p.session.clone()) else {
            return fail(format!("{agent_id} ya no está abierto."));
        };
        let who = state
            .pane(caller)
            .map_or(caller, |p| label(&p.name))
            .to_owned();
        let waiting = state.latest_task(agent_id).filter(|t| {
            t.asking.is_some()
                || t.report
                    .as_ref()
                    .is_some_and(|r| r.status == ReportStatus::Blocked)
        });
        let Some(task) = waiting else {
            return fail(format!(
                "{agent_id} no está esperando una respuesta. Para darle una tarea nueva usa delegate_task."
            ));
        };
        if task.caller != caller {
            return fail(format!(
                "Solo quien le pasó la tarea ({}) le contesta.",
                task.caller
            ));
        }
        task.asking = None;
        task.nudged = false;
        // Si estaba bloqueado, sigue con la misma tarea.
        if task.report.take().is_some() {
            task.ended = None;
            task.notified = false;
        }
        session.send_prompt(&format!(
            "[Tutti] Respuesta de {who} a tu pregunta:\n{answer}\n\nSigue con tu tarea y, al acabarla, llama a report_done."
        ));
        ok("Respuesta enviada: sigue con su tarea y te aviso cuando acabe.")
    }

    /// Lo que se ve de un agente; `None` si no existe.
    fn output(&self, agent_id: &str, lines: usize) -> Option<Value> {
        let mut state = self.state();
        let session = state.pane(agent_id)?.session.clone();
        let idle = session.idle_seconds();
        let mut out = json!({
            "agent_id": agent_id,
            "busy": idle < BUSY_SECONDS,
            "idle_seconds": (idle * 10.0).round() / 10.0,
            "text": session.screen_text(lines.clamp(5, 400)),
        });
        if idle >= BUSY_SECONDS && launch::awaiting_input(&session.screen_text(INPUT_ROWS)) {
            out["awaiting_input"] = true.into();
        }
        // Solo lo de su última tarea: lo de una anterior no dice nada de la actual.
        if let Some(task) = state.latest_task(agent_id) {
            if let Some(r) = &task.report {
                let status = match r.status {
                    ReportStatus::Done => "done",
                    ReportStatus::Blocked => "blocked",
                    ReportStatus::Failed => "failed",
                };
                out["report"] = json!({ "status": status, "summary": r.summary, "files": r.files });
            }
            if let Some((question, _)) = &task.asking {
                out["question"] = question.clone().into();
            }
        }
        Some(out)
    }

    fn wait_agent(&self, agent_id: &str, timeout: Duration, quiet: f64, lines: usize) -> Reply {
        let deadline = Instant::now() + timeout;
        loop {
            let Some(mut out) = self.output(agent_id, lines) else {
                return fail("No existe ese agente.");
            };
            let idle = out["idle_seconds"].as_f64().unwrap_or_default();
            let (finished, note) = if out.get("question").is_some() {
                let note = format!(
                    "No terminó: espera tu respuesta a su pregunta. Contéstale con answer_agent(agent_id: \"{agent_id}\", answer: ...) y no hagas tú su tarea."
                );
                (Some(false), Some(note))
            } else if out.get("report").is_some() || idle >= quiet {
                // Ya tiene el resultado: no hace falta avisarle.
                for t in &mut self.state().tasks {
                    if t.agent_id == agent_id {
                        t.notified = true;
                    }
                }
                (Some(true), None)
            } else if out.get("awaiting_input").is_some() {
                let note = "El agente espera un permiso o una respuesta del usuario en su panel.";
                (Some(false), Some(note.to_owned()))
            } else if Instant::now() >= deadline {
                let note = "Se agotó la espera; el agente sigue trabajando.";
                (Some(false), Some(note.to_owned()))
            } else {
                (None, None)
            };
            if let Some(finished) = finished {
                out["finished"] = finished.into();
                if let Some(note) = note {
                    out["note"] = note.into();
                }
                return Ok(out);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    fn list_roles(&self, caller: &str) -> Reply {
        let cwd = {
            let state = self.state();
            let pane = state.pane(caller).or_else(|| state.leader());
            pane.map(|p| p.cwd.clone())
        };
        let Some(cwd) = cwd else {
            return fail("No se sabe de qué proyecto: abre un agente en la carpeta del proyecto.");
        };
        let roles = plan::roles(&project_root(&cwd));
        if roles.is_empty() {
            return ok("No hay roles en este proyecto.");
        }
        ok(json!({ "roles": roles.iter().map(plan::Role::to_json).collect::<Vec<_>>() }))
    }

    fn assign_roles(&self, caller: &str, list: &Value) -> Reply {
        let me = self.me(caller)?;
        let tasks: Vec<(String, String)> = list
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                let text = |key: &str| x[key].as_str().unwrap_or_default().trim().to_owned();
                (text("role"), text("task"))
            })
            .collect();
        if tasks.is_empty() || tasks.iter().any(|(r, t)| r.is_empty() || t.is_empty()) {
            return fail(
                "Falta `tasks`: una lista de { role, task } con el nombre de cada rol y su tarea.",
            );
        }
        let roles = plan::roles(&project_root(&me.cwd));
        if roles.is_empty() {
            return fail("No hay roles en este proyecto: se crean en su carpeta de roles.");
        }
        let id = {
            let mut state = self.state();
            state.plan_count += 1;
            state.plan_count
        };
        let new = plan::build(id, caller, &roles, &tasks)?;
        let order = new.launch_order();
        {
            let mut state = self.state();
            state.plans.push(new);
            let extra = state.plans.len().saturating_sub(MAX_PLANS);
            state.plans.drain(..extra);
        }
        self.start_ready(id);
        let state = self.state();
        let mut status = state
            .plans
            .iter()
            .find(|p| p.id == id)
            .map(Plan::status)
            .unwrap_or_default();
        status["launch_order"] = json!(order);
        status["message"] = "Plan en marcha: lancé los roles que no esperan a nadie. Tutti lanza el resto solo cuando terminen aquellos de los que dependen y te avisa con «[Tutti]»; no hace falta que lo vigiles. Consulta roles_status cuando quieras.".into();
        Ok(status)
    }

    fn roles_status(&self, caller: &str) -> Reply {
        let plans: Vec<Value> = self
            .state()
            .plans
            .iter()
            .filter(|p| p.caller == caller)
            .map(Plan::status)
            .collect();
        if plans.is_empty() {
            ok("No has lanzado ningún plan con assign_roles.")
        } else {
            ok(json!({ "plans": plans }))
        }
    }

    /// Abre los agentes de los roles que ya pueden empezar.
    fn start_ready(&self, plan_id: u64) {
        let ready: Vec<(usize, String, Delegation)> = {
            let mut state = self.state();
            let Some(plan) = state.plans.iter_mut().find(|p| p.id == plan_id) else {
                return;
            };
            let indexes = plan.ready();
            indexes
                .into_iter()
                .map(|i| {
                    let prompt = plan.prompt(i);
                    let item = &mut plan.items[i];
                    item.state = plan::State::Launching;
                    let role = &item.role;
                    let given = |v: &str| (!v.is_empty()).then(|| v.to_owned());
                    let wanted = Delegation {
                        target: given(&role.agent).unwrap_or_else(|| "auto".into()),
                        task: prompt,
                        difficulty: Some(role.level()),
                        model: given(&role.model).filter(|_| !role.agent.is_empty()),
                        ..Delegation::default()
                    };
                    (i, plan.caller.clone(), wanted)
                })
                .collect()
        };
        for (index, caller, wanted) in ready {
            let result = self.delegate(&caller, wanted);
            let mut state = self.state();
            let task_id = result
                .as_ref()
                .ok()
                .and_then(|d| state.latest_task(&d.agent_id).map(|t| t.id));
            let Some(plan) = state.plans.iter_mut().find(|p| p.id == plan_id) else {
                return;
            };
            let item = &mut plan.items[index];
            let role = item.role.name.clone();
            let note = match result {
                Ok(done) => {
                    item.state = plan::State::Running;
                    item.task_id = task_id;
                    item.agent_id = Some(done.agent_id.clone());
                    format!(
                        "[Tutti] Plan {plan_id}: empezó el rol «{role}» ({}).",
                        done.agent_id
                    )
                }
                Err(e) => {
                    let why = e.as_str().unwrap_or_default().to_owned();
                    item.note = Some(why.clone());
                    // Sin sitio ahora: se reintenta en el siguiente ciclo.
                    if why.starts_with(NO_ROOM) {
                        item.state = plan::State::Waiting;
                        continue;
                    }
                    item.state = plan::State::Failed;
                    format!("[Tutti] Plan {plan_id}: no se pudo lanzar el rol «{role}»: {why}")
                }
            };
            state.notify(&caller, note);
        }
    }

    /// Da por terminados los roles cuyo agente acabó y salta los que dependen de uno fallido.
    /// Devuelve los planes que siguen en marcha.
    fn advance_plans(&self) -> Vec<u64> {
        let mut state = self.state();
        let mut notes = Vec::new();
        let mut active = Vec::new();
        let mut plans = std::mem::take(&mut state.plans);
        for p in plans.iter_mut().filter(|p| !p.announced) {
            let id = p.id;
            for item in &mut p.items {
                if item.state != plan::State::Running {
                    continue;
                }
                let index = state.tasks.iter().position(|t| Some(t.id) == item.task_id);
                let status = index.map_or(Status::Closed, |i| state.status(i));
                let report = index.and_then(|i| state.tasks[i].report.clone());
                let role = &item.role.name;
                match status {
                    Status::Done => {
                        item.state = plan::State::Done;
                        if let Some(r) = report {
                            item.summary = Some(r.summary);
                            item.files = r.files;
                        }
                        notes.push((
                            p.caller.clone(),
                            format!("[Tutti] Plan {id}: terminó el rol «{role}»."),
                        ));
                    }
                    Status::Failed | Status::Closed => {
                        item.state = plan::State::Failed;
                        item.note = if status == Status::Closed {
                            Some("su agente se cerró antes de terminar".into())
                        } else {
                            report.map(|r| r.summary)
                        };
                        let why = item
                            .note
                            .as_ref()
                            .map(|n| format!(": {n}"))
                            .unwrap_or_default();
                        notes.push((
                            p.caller.clone(),
                            format!("[Tutti] Plan {id}: falló el rol «{role}»{why}."),
                        ));
                    }
                    _ => {}
                }
            }
            for i in p.blocked_by_failure() {
                let item = &mut p.items[i];
                item.state = plan::State::Skipped;
                item.note = Some("depende de un rol que falló".into());
                let note = format!(
                    "[Tutti] Plan {id}: no se lanza «{}» porque {} no terminó bien.",
                    item.role.name,
                    item.waits_for.join(", ")
                );
                notes.push((p.caller.clone(), note));
            }
            if p.finished() {
                p.announced = true;
                let lines: Vec<String> = p
                    .items
                    .iter()
                    .map(|i| {
                        let detail = i.summary.as_ref().or(i.note.as_ref());
                        let detail = detail
                            .map(|d| format!(" — {}", one_line(d, 120)))
                            .unwrap_or_default();
                        format!("- {}: {}{detail}", i.role.name, i.state.label())
                    })
                    .collect();
                notes.push((
                    p.caller.clone(),
                    format!("[Tutti] Plan {id} terminado:\n{}", lines.join("\n")),
                ));
            } else {
                active.push(id);
            }
        }
        state.plans = plans;
        for (caller, note) in notes {
            state.notify(&caller, note);
        }
        active
    }

    /// Recuerda `report_done`, señala las tareas largas, anota cómo acabaron y avisa a quien las
    /// pasó.
    fn check_tasks(&self) {
        let mut state = self.state();
        let mut toasts = Vec::new();
        let mut scores = Vec::new();
        for i in 0..state.tasks.len() {
            let status = state.status(i);
            let pane = state.pane(&state.tasks[i].agent_id).cloned();
            let connected = state.connected.contains(&state.tasks[i].agent_id);
            let t = &mut state.tasks[i];
            // En el historial: terminada es acierto; fallida o cerrada, fallo.
            if !t.scored
                && matches!(status, Status::Done | Status::Failed | Status::Closed)
                && let Some(difficulty) = t.difficulty
            {
                t.scored = true;
                scores.push((
                    t.command.clone(),
                    t.model.clone(),
                    t.cwd.clone(),
                    difficulty,
                    status == Status::Done,
                ));
            }
            if t.notified {
                continue;
            }
            match status {
                Status::NeedsInput => {
                    if !t.asked_input {
                        t.asked_input = true;
                        toasts.push(tv("m.hub.needsInput", &[("agent", label(&t.agent))]));
                    }
                }
                Status::Working => {
                    t.asked_input = false;
                    if let Some(pane) = &pane
                        && connected
                        && !t.nudged
                        && pane.session.idle_seconds() >= tasks::NUDGE_SECONDS
                    {
                        t.nudged = true;
                        pane.session.send_prompt(tasks::NUDGE);
                    }
                    if !t.slow_noted && t.started.elapsed() > tasks::SLOW {
                        t.slow_noted = true;
                        let note = format!(
                            "[Tutti] {} ({}) lleva más de {} min con la tarea «{}». Mira su pantalla con read_agent_output por si se atascó.",
                            t.agent,
                            t.agent_id,
                            tasks::SLOW.as_secs() / 60,
                            one_line(&t.task, 80)
                        );
                        let caller = t.caller.clone();
                        state.notify(&caller, note);
                    }
                }
                _ => {
                    if status == Status::Blocked
                        && let Some((_, at)) = t.asking
                    {
                        // El usuario le contestó en su propio panel.
                        if pane.is_some_and(|p| p.session.submitted_after(at)) {
                            t.asking = None;
                            t.nudged = false;
                        }
                        continue;
                    }
                    t.notified = true;
                    let note = tasks::outcome_note(t, status);
                    let caller = t.caller.clone();
                    state.notify(&caller, note);
                }
            }
        }
        let woke = !toasts.is_empty();
        state.notices.append(&mut toasts);
        drop(state);
        // Fuera del candado: lee y escribe archivos.
        for (command, model, cwd, difficulty, success) in scores {
            let model = model.or_else(|| models::current(&command, &cwd));
            assign::record_outcome(&command, model.as_deref(), difficulty, success);
        }
        if woke {
            (self.0.wake)();
        }
    }

    /// Escribe a cada agente sus avisos, juntos, cuando está libre y nadie teclea en su panel.
    fn deliver_notices(&self) {
        let mut state = self.state();
        let ready: Vec<Pane> = state
            .panes
            .iter()
            .filter(|p| {
                state.inbox.get(&p.id).is_some_and(|(since, _)| {
                    p.session.typed_seconds() >= TYPING_QUIET_SECONDS
                        && (p.session.idle_seconds() >= 3.0 || since.elapsed() >= PATIENCE)
                })
            })
            .cloned()
            .collect();
        for pane in ready {
            if let Some((_, list)) = state.inbox.remove(&pane.id) {
                pane.session.send_prompt(&list.join("\n\n"));
            }
        }
    }

    fn tick(&self) {
        self.check_tasks();
        for plan in self.advance_plans() {
            // Abrir un agente espera a la interfaz: en otro hilo.
            let hub = self.clone();
            std::thread::spawn(move || hub.start_ready(plan));
        }
        self.deliver_notices();
        self.refresh_view();
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/mod.rs"]
pub mod tests;
