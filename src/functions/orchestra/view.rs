//! Lo que la interfaz enseña del reparto (marcas de las pestañas y tareas delegadas) y lo que el
//! usuario puede pedirle: elegir líder, quitar las tareas terminadas y lanzar los roles.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::{Hub, INPUT_ROWS, MAX_PLANS, State, label, launch, models, plan, project_root};
use crate::functions::orchestra::tasks::{Status, one_line};
use crate::i18n::{t, tv};

/// Sin salida durante este tiempo y con la pregunta en pantalla: está esperando.
const ASKING_PAUSE_SECONDS: f64 = 3.0;
const QUESTION_ROWS: usize = 15;

/// Lo que se marca en la pestaña de un agente.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Mark {
    /// Avisos de Tutti que esperan a que esté libre.
    pub inbox: usize,
    /// Parado esperando un permiso o una respuesta en su panel.
    pub asking: bool,
    /// Quién lo abrió: su id y su nombre.
    pub parent: Option<(String, String)>,
    /// El rol que lleva en un plan y si está trabajando.
    pub role: Option<(String, bool)>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct TaskInfo {
    pub id: u64,
    pub agent_id: String,
    pub agent: String,
    pub caller: String,
    pub task: String,
    pub model: Option<String>,
    pub difficulty: Option<&'static str>,
    pub started: Instant,
    pub ended: Option<Instant>,
    pub status: Status,
    pub summary: Option<String>,
    pub files: Vec<String>,
    pub question: Option<String>,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct View {
    /// `None` si solo hay un agente abierto: no hace falta marcarlo.
    pub leader: Option<String>,
    pub marks: HashMap<String, Mark>,
    /// De la más reciente a la más antigua.
    pub tasks: Vec<TaskInfo>,
}

/// Un agente que acaba de pararse a esperar al usuario.
#[derive(Clone, PartialEq, Debug)]
pub struct Attention {
    pub id: String,
    pub name: String,
}

/// Cuántos roles tiene el proyecto.
pub fn role_count(project: &Path) -> usize {
    plan::roles(project).len()
}

impl State {
    /// Avisa una vez de cada pregunta nueva: si tras responderla sigue en pantalla, es la misma.
    fn check_attention(&mut self) {
        let panes = self.panes.clone();
        for p in panes {
            if p.session.idle_seconds() < ASKING_PAUSE_SECONDS {
                self.asking.remove(&p.id);
                continue;
            }
            let screen = p.session.screen_text(INPUT_ROWS);
            if !launch::awaiting_input(&screen) {
                self.asking.remove(&p.id);
                self.told.remove(&p.id);
                continue;
            }
            let lines: Vec<&str> = screen.lines().map(str::trim).collect();
            let question = lines[lines.len().saturating_sub(QUESTION_ROWS)..].join("\n");
            self.asking.insert(p.id.clone());
            if self.told.get(&p.id) != Some(&question) {
                self.told.insert(p.id.clone(), question);
                self.attention.push(Attention {
                    id: p.id,
                    name: p.name,
                });
            }
        }
    }

    fn view(&mut self) -> View {
        let mut tasks = Vec::new();
        for i in (0..self.tasks.len()).rev() {
            let status = self.status(i);
            let t = &self.tasks[i];
            tasks.push(TaskInfo {
                id: t.id,
                agent_id: t.agent_id.clone(),
                agent: t.agent.clone(),
                caller: t.caller_name.clone(),
                task: t.task.clone(),
                model: t.model.clone(),
                difficulty: t.difficulty.map(|d| d.id()),
                started: t.started,
                ended: t.ended,
                status,
                summary: t.report.as_ref().map(|r| r.summary.clone()),
                files: t
                    .report
                    .as_ref()
                    .map(|r| r.files.clone())
                    .unwrap_or_default(),
                question: t.asking.as_ref().map(|(q, _)| q.clone()),
            });
        }
        let mut marks: HashMap<String, Mark> = self
            .panes
            .iter()
            .map(|p| {
                let parent = p.parent.as_ref().map(|id| {
                    let name = self.pane(id).map_or(id.as_str(), |x| label(&x.name));
                    (id.clone(), name.to_owned())
                });
                let mark = Mark {
                    inbox: self.inbox.get(&p.id).map_or(0, |(_, list)| list.len()),
                    asking: self.asking.contains(&p.id),
                    parent,
                    role: None,
                };
                (p.id.clone(), mark)
            })
            .collect();
        for item in self.plans.iter().flat_map(|p| &p.items) {
            if item.state != plan::State::Running {
                continue;
            }
            if let Some(mark) = item.agent_id.as_ref().and_then(|id| marks.get_mut(id)) {
                let working = tasks
                    .iter()
                    .any(|t| Some(t.id) == item.task_id && t.status == Status::Working);
                mark.role = Some((item.role.title.clone(), working));
            }
        }
        let leader = self
            .leader()
            .filter(|_| self.panes.len() > 1)
            .map(|p| p.id.clone());
        View {
            leader,
            marks,
            tasks,
        }
    }
}

impl Hub {
    pub fn view(&self) -> Arc<View> {
        self.0
            .view
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Rehace lo que ve la interfaz y la despierta si cambió.
    pub(super) fn refresh_view(&self) {
        let (mut view, cwds, news) = {
            let mut state = self.state();
            state.check_attention();
            let view = state.view();
            let cwds: HashMap<u64, (String, PathBuf)> = state
                .tasks
                .iter()
                .map(|t| (t.id, (t.command.clone(), t.cwd.clone())))
                .collect();
            (view, cwds, !state.attention.is_empty())
        };
        // El modelo de quien no lo pidió se lee de sus archivos, fuera del candado.
        let mut known: HashMap<(String, PathBuf), Option<String>> = HashMap::new();
        for task in view.tasks.iter_mut().filter(|t| t.model.is_none()) {
            if let Some(key) = cwds.get(&task.id) {
                task.model = known
                    .entry(key.clone())
                    .or_insert_with(|| models::current(&key.0, &key.1))
                    .clone();
            }
        }
        let changed = {
            let mut shown = self.0.view.lock().unwrap_or_else(|e| e.into_inner());
            let changed = **shown != view;
            if changed {
                *shown = Arc::new(view);
            }
            changed
        };
        if changed || news {
            (self.0.wake)();
        }
    }

    pub fn take_attention(&self) -> Vec<Attention> {
        std::mem::take(&mut self.state().attention)
    }

    /// El usuario elige otro líder.
    pub fn set_leader(&self, id: &str) {
        {
            let mut state = self.state();
            if state.pane(id).is_none() {
                return;
            }
            state.chosen = Some(id.to_owned());
        }
        self.refresh_view();
    }

    /// Quita las tareas terminadas o cuyo agente se cerró.
    pub fn clear_finished(&self) {
        {
            let mut state = self.state();
            let keep: Vec<bool> = (0..state.tasks.len())
                .map(|i| matches!(state.status(i), Status::Working | Status::NeedsInput))
                .collect();
            let mut keep = keep.into_iter();
            state.tasks.retain(|_| keep.next().unwrap_or(true));
        }
        self.refresh_view();
    }

    /// Lanza todos los roles del proyecto con un mismo objetivo, en el orden de sus dependencias.
    /// Reparte (y recibe los avisos) el líder o, si es de otro proyecto, el primer agente de este.
    /// Los agentes se abren en otro hilo: la interfaz tiene que seguir para abrirlos.
    pub fn run_roles(&self, project: &Path, goal: &str) -> Result<String, String> {
        let roles = plan::roles(project);
        if roles.is_empty() {
            return Err(t("m.hub.noRoles").into());
        }
        let panes = {
            let state = self.state();
            let mut panes = state.panes.clone();
            let leader = state.leader().map(|p| p.id.clone());
            panes.sort_by_key(|p| Some(&p.id) != leader.as_ref());
            panes
        };
        let caller = panes
            .into_iter()
            .find(|p| project_root(&p.cwd) == project)
            .ok_or_else(|| t("m.hub.noCaller").to_owned())?;
        let tasks: Vec<(String, String)> = roles
            .iter()
            .map(|r| (r.name.clone(), one_line(goal, usize::MAX)))
            .collect();
        let (id, order) = {
            let mut state = self.state();
            let id = state.plan_count + 1;
            let new = plan::build(id, &caller.id, &roles, &tasks)?;
            let order = new.launch_order().join(" → ");
            state.plan_count = id;
            state.plans.push(new);
            let extra = state.plans.len().saturating_sub(MAX_PLANS);
            state.plans.drain(..extra);
            (id, order)
        };
        let hub = self.clone();
        std::thread::spawn(move || {
            hub.start_ready(id);
            hub.refresh_view();
        });
        let vars = [("agent", label(&caller.name)), ("order", &order)];
        Ok(tv("m.hub.rolesRunning", &vars))
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/view.rs"]
mod tests;
