//! MCP desactivados: se quitan del agente (que no tiene interruptor) y Tutti guarda en sus ajustes cómo
//! estaban para volver a ponerlos. Mismo formato que la app anterior; lo que ella cifró con el llavero
//! (`sealed`) no se puede abrir desde aquí y queda bloqueado.

use std::path::Path;

use serde_json::{Value, json};

use super::{Agent, Object, Scope, Server, Spec};
use crate::functions::system::storage;

const KEY: &str = "mcpDisabled";

#[derive(Clone)]
pub struct Entry {
    pub agent: Agent,
    pub scope: Scope,
    pub name: String,
    pub project: Option<String>,
    pub spec: Spec,
    pub locked: bool,
}

fn all() -> Vec<Value> {
    storage::setting(KEY)
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn spec_to_json(s: &Spec) -> Value {
    let mut v = json!({ "name": s.name, "kind": if s.remote { "remote" } else { "local" } });
    if s.remote {
        v["url"] = s.url.clone().into();
        v["headers"] = json!(s.headers);
        if s.sse {
            v["transport"] = "sse".into();
        }
    } else {
        v["command"] = s.command.clone().into();
        v["args"] = json!(s.args);
    }
    v["env"] = json!(s.env);
    v
}

fn spec_from_json(v: &Value) -> Spec {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let map = |k: &str| serde_json::from_value(v[k].clone()).unwrap_or_default();
    Spec {
        name: text("name"),
        remote: v["kind"] == "remote",
        url: text("url"),
        sse: v["transport"] == "sse",
        command: text("command"),
        args: serde_json::from_value(v["args"].clone()).unwrap_or_default(),
        headers: map("headers"),
        env: map("env"),
    }
}

fn decode(v: &Value) -> Option<Entry> {
    Some(Entry {
        agent: Agent::from_id(v["agent"].as_str()?)?,
        scope: Scope::from_id(v["scope"].as_str()?)?,
        name: v["name"].as_str()?.to_owned(),
        project: v["project"].as_str().map(str::to_owned),
        spec: spec_from_json(&v["spec"]),
        locked: v["sealed"].is_string(),
    })
}

/// El proyecto solo cuenta si el alcance no es global.
fn project_key(scope: Scope, project: Option<&Path>) -> Option<String> {
    (scope != Scope::Global)
        .then(|| project.map(|p| p.to_string_lossy().into_owned()))
        .flatten()
}

fn same(e: &Entry, server: &Server, project: Option<&Path>) -> bool {
    e.agent == server.agent
        && e.scope == server.scope
        && e.name.eq_ignore_ascii_case(&server.name)
        && e.project == project_key(server.scope, project)
}

pub fn find(server: &Server, project: Option<&Path>) -> Option<Entry> {
    all()
        .iter()
        .filter_map(decode)
        .find(|e| same(e, server, project))
}

pub fn remove(server: &Server, project: Option<&Path>) {
    let mut list = all();
    list.retain(|v| decode(v).is_none_or(|e| !same(&e, server, project)));
    storage::set_setting(KEY, list.into());
}

pub fn add(server: &Server, spec: &Spec, project: Option<&Path>) {
    remove(server, project);
    let mut list = all();
    list.push(json!({
        "agent": server.agent.id(),
        "scope": server.scope.id(),
        "name": server.name,
        "project": project_key(server.scope, project),
        "spec": spec_to_json(spec),
    }));
    storage::set_setting(KEY, list.into());
}

fn config_of(s: &Spec) -> Object {
    let mut v = if s.remote {
        json!({ "url": s.url })
    } else {
        json!({ "command": s.command, "args": s.args })
    };
    if s.sse {
        v["type"] = "sse".into();
    }
    if !s.headers.is_empty() {
        v["headers"] = json!(s.headers);
    }
    if !s.env.is_empty() {
        v["env"] = json!(s.env);
    }
    v.as_object().cloned().unwrap_or_default()
}

/// Los que valen para `project`, con la forma de un servidor de la lista.
pub fn servers(project: Option<&Path>) -> Vec<Server> {
    let here = project.map(|p| p.to_string_lossy().into_owned());
    all()
        .iter()
        .filter_map(decode)
        .filter(|e| e.scope == Scope::Global || (here.is_some() && e.project == here))
        .map(|e| {
            let target = if e.spec.remote {
                e.spec.url.clone()
            } else {
                std::iter::once(e.spec.command.clone())
                    .chain(e.spec.args.clone())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            Server {
                name: e.name,
                agent: e.agent,
                scope: e.scope,
                remote: e.spec.remote,
                target,
                config: config_of(&e.spec),
                source: Default::default(),
                disabled: true,
            }
        })
        .collect()
}
