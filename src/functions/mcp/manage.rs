//! Añadir, quitar, editar, apagar y encender servidores. Se usa la CLI de cada agente (`claude mcp …`)
//! para respetar su formato; donde no la hay, se edita su archivo. Todo bloquea: llamar desde un hilo.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{
    Agent, Object, Scope, Server, Spec, codex_config, disabled, extended_path, mirror,
    opencode_global_config, read_json, servers_file, spec_from_config, write_atomic, write_json,
};

pub type Outcome = Result<(), String>;

pub fn validate(spec: &Spec) -> Outcome {
    let name = &spec.name;
    let ok = name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !ok {
        return Err("El nombre solo puede tener letras, números, - y _".to_owned());
    }
    if spec.remote {
        let rest = spec
            .url
            .strip_prefix("http://")
            .or_else(|| spec.url.strip_prefix("https://"));
        if rest.is_none_or(|r| r.is_empty() || r.contains(char::is_whitespace)) {
            return Err("La URL debe empezar por http:// o https://".to_owned());
        }
    } else if spec.command.trim().is_empty() {
        return Err("Escribe el comando que arranca el servidor".to_owned());
    }
    Ok(())
}

/// El comando que añade el servidor con la CLI del agente (Cursor Agent no tiene: se escribe su archivo).
pub fn add_argv(agent: Agent, spec: &Spec, scope: Scope) -> Vec<String> {
    let mut argv: Vec<String> = Vec::new();
    macro_rules! push {
        ($($a:expr),*) => {{ $(argv.push($a.to_string());)* }};
    }
    let transport = if spec.sse { "sse" } else { "http" };
    match agent {
        Agent::Claude => {
            let cli_scope = match scope {
                Scope::Global => "user",
                Scope::Project => "local",
                Scope::Shared => "project",
            };
            // El nombre va antes: -H y -e aceptan varios valores.
            push!("claude", "mcp", "add", spec.name);
            if spec.remote {
                push!(spec.url, "--transport", transport, "-s", cli_scope);
                for (k, v) in &spec.headers {
                    push!("-H", format!("{k}: {v}"));
                }
            } else {
                push!("-s", cli_scope);
                for (k, v) in &spec.env {
                    push!("-e", format!("{k}={v}"));
                }
                push!("--", spec.command);
                argv.extend(spec.args.clone());
            }
        }
        // Qwen Code es un derivado de Gemini CLI: mismos argumentos.
        Agent::Gemini | Agent::Qwen => {
            let cli_scope = if scope == Scope::Global {
                "user"
            } else {
                "project"
            };
            push!(agent.id(), "mcp", "add", "-s", cli_scope);
            if spec.remote {
                push!("-t", transport);
                for (k, v) in &spec.headers {
                    push!("-H", format!("{k}: {v}"));
                }
                push!(spec.name, spec.url);
            } else {
                for (k, v) in &spec.env {
                    push!("-e", format!("{k}={v}"));
                }
                push!(spec.name, spec.command);
                argv.extend(spec.args.clone());
            }
        }
        // Las opciones van antes del nombre.
        Agent::Agy => {
            push!("agy", "mcp", "add");
            for (k, v) in &spec.headers {
                push!("--header", format!("{k}: {v}"));
            }
            for (k, v) in &spec.env {
                push!("--env", format!("{k}={v}"));
            }
            if spec.remote {
                push!(spec.name, spec.url);
            } else {
                push!(spec.name, "--", spec.command);
                argv.extend(spec.args.clone());
            }
        }
        Agent::Codex => {
            push!("codex", "mcp", "add", spec.name);
            if spec.remote {
                push!("--url", spec.url);
            } else {
                for (k, v) in &spec.env {
                    push!("--env", format!("{k}={v}"));
                }
                push!("--", spec.command);
                argv.extend(spec.args.clone());
            }
        }
        Agent::Opencode => {
            push!("opencode", "mcp", "add");
            if scope == Scope::Global {
                push!("--global");
            }
            if spec.remote {
                push!("--url", spec.url);
                for (k, v) in &spec.headers {
                    push!("--header", format!("{k}={v}"));
                }
                push!(spec.name);
            } else {
                for (k, v) in &spec.env {
                    push!("--env", format!("{k}={v}"));
                }
                push!(spec.name, "--", spec.command);
                argv.extend(spec.args.clone());
            }
        }
        Agent::Cursor => {}
    }
    argv
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut text);
        }
        String::from_utf8_lossy(&text).trim().to_owned()
    })
}

/// Lanza la CLI de un agente (60 s como mucho).
fn run(argv: &[String], cwd: Option<&Path>) -> Outcome {
    let path = extended_path();
    let program = std::env::split_paths(&path)
        .map(|d| d.join(&argv[0]))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("{} no está instalado", argv[0]))?;
    let mut command = Command::new(program);
    command
        .args(&argv[1..])
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if started.elapsed() > Duration::from_secs(60) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("No respondió a tiempo".to_owned());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    if status.success() {
        return Ok(());
    }
    let (out, err) = (
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default(),
    );
    let text = if err.is_empty() { out } else { err };
    Err(if text.is_empty() {
        status.to_string()
    } else {
        text
    })
}

/// Lleva a Antigravity y Codex el cambio de `name` en `.mcp.json`.
fn mirror(project: &Path, name: &str, force: Option<Agent>) -> Outcome {
    mirror::mirror_to_agy(project, name, force == Some(Agent::Agy))
        .and_then(|()| mirror::mirror_to_codex(project, name, force == Some(Agent::Codex)))
        .map_err(|e| format!("No se pudo llevar el cambio a Antigravity o Codex: {e}"))
}

/// La entrada de `.mcp.json`, como la escribe `claude mcp add -s project`.
fn claude_entry(spec: &Spec) -> Value {
    if !spec.remote {
        return json!({ "type": "stdio", "command": spec.command, "args": spec.args, "env": spec.env });
    }
    let mut v = json!({ "type": if spec.sse { "sse" } else { "http" }, "url": spec.url });
    if !spec.headers.is_empty() {
        v["headers"] = json!(spec.headers);
    }
    v
}

/// Añade o quita (`entry` vacío) una entrada de `mcpServers` conservando lo demás del archivo.
fn edit_servers(file: &Path, name: &str, entry: Option<Value>) -> Result<bool, String> {
    // Un archivo que no se entiende no se reescribe: se perdería lo que tiene.
    if let Ok(text) = std::fs::read_to_string(file)
        && !text.trim().is_empty()
        && serde_json::from_str::<Object>(&text).is_err()
    {
        return Err(format!(
            "No se pudo editar {}: no es un JSON válido",
            file.display()
        ));
    }
    let mut data = read_json(file);
    let mut servers = data
        .get("mcpServers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let found = match entry {
        Some(entry) => {
            servers.insert(name.to_owned(), entry);
            true
        }
        None => servers.shift_remove(name).is_some(),
    };
    if found {
        data.insert("mcpServers".into(), servers.into());
        write_json(file, &data)?;
    }
    Ok(found)
}

fn removed(found: bool) -> Outcome {
    found
        .then_some(())
        .ok_or_else(|| "No estaba en el archivo".to_owned())
}

pub fn add(agent: Agent, spec: &Spec, scope: Scope, project: Option<&Path>) -> Outcome {
    validate(spec)?;
    if agent == Agent::Codex && spec.remote && spec.sse {
        return Err("Codex solo admite MCP remotos por Streamable HTTP, no por SSE".to_owned());
    }
    if agent == Agent::Codex && scope == Scope::Global && spec.remote && !spec.headers.is_empty() {
        return Err("Codex no permite cabeceras al añadir un MCP remoto desde su CLI".to_owned());
    }
    if scope != Scope::Global && project.is_none() {
        return Err("Abre un proyecto para añadirlo solo a él".to_owned());
    }
    if agent == Agent::Cursor {
        let file = servers_file(agent, project.filter(|_| scope != Scope::Global));
        let mut entry = if spec.remote {
            json!({ "url": spec.url })
        } else {
            json!({ "command": spec.command })
        };
        if spec.remote && !spec.headers.is_empty() {
            entry["headers"] = json!(spec.headers);
        }
        if !spec.remote && !spec.args.is_empty() {
            entry["args"] = json!(spec.args);
        }
        if !spec.remote && !spec.env.is_empty() {
            entry["env"] = json!(spec.env);
        }
        return edit_servers(&file, &spec.name, Some(entry)).map(|_| ());
    }
    // En el proyecto, Antigravity y Codex son un espejo de `.mcp.json`: se añade allí.
    if matches!(agent, Agent::Agy | Agent::Codex)
        && scope != Scope::Global
        && let Some(project) = project
    {
        if !mirror::shared_servers(project).contains_key(&spec.name) {
            add(Agent::Claude, spec, Scope::Shared, Some(project))?;
        }
        return mirror(project, &spec.name, Some(agent));
    }
    run(&add_argv(agent, spec, scope), project)?;
    match project {
        Some(project) if agent == Agent::Claude && scope == Scope::Shared => {
            mirror(project, &spec.name, None)
        }
        _ => Ok(()),
    }
}

/// Quita `name` de un opencode.json, esté donde esté.
fn remove_from_opencode(file: &Path, name: &str) -> Result<bool, String> {
    let mut data = read_json(file);
    let Some(mcp) = data.get_mut("mcp").and_then(Value::as_object_mut) else {
        return Ok(false);
    };
    let mut found = mcp
        .get_mut("servers")
        .and_then(Value::as_object_mut)
        .is_some_and(|s| s.shift_remove(name).is_some());
    if name != "servers" {
        found |= mcp.shift_remove(name).is_some();
    }
    if found {
        write_json(file, &data)?;
    }
    Ok(found)
}

/// Lo quita del agente.
fn remove(server: &Server, project: Option<&Path>) -> Outcome {
    let name = &server.name;
    let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let global = server.scope == Scope::Global;
    match server.agent {
        Agent::Claude => {
            let cli_scope = match server.scope {
                Scope::Global => "user",
                Scope::Project => "local",
                Scope::Shared => "project",
            };
            run(
                &words(&["claude", "mcp", "remove", name, "-s", cli_scope]),
                project,
            )?;
            match project {
                Some(project) if server.scope == Scope::Shared => mirror(project, name, None),
                _ => Ok(()),
            }
        }
        Agent::Gemini | Agent::Qwen => {
            let cli_scope = if global { "user" } else { "project" };
            run(
                &words(&[server.agent.id(), "mcp", "remove", "-s", cli_scope, name]),
                project,
            )
        }
        Agent::Cursor => {
            let file = servers_file(server.agent, project.filter(|_| !global));
            removed(edit_servers(&file, name, None)?)
        }
        Agent::Agy if !global => {
            let file = if server.source.as_os_str().is_empty() {
                mirror::agy_plugin_config(project.ok_or("Falta el proyecto")?)
            } else {
                server.source.clone()
            };
            removed(edit_servers(&file, name, None)?)
        }
        Agent::Agy => run(&words(&["agy", "mcp", "remove", name]), project),
        Agent::Codex if !global => {
            let file = if server.source.as_os_str().is_empty() {
                project
                    .map(mirror::codex_project_config)
                    .unwrap_or_else(codex_config)
            } else {
                server.source.clone()
            };
            let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let next = mirror::without_codex_server(&text, name);
            if next != text {
                write_atomic(&file, &next)?;
            }
            removed(next != text)
        }
        Agent::Codex => run(&words(&["codex", "mcp", "remove", name]), project),
        // OpenCode no trae `mcp remove`: se edita su archivo.
        Agent::Opencode => {
            let file = match project {
                Some(project) if !global => project.join("opencode.json"),
                _ => opencode_global_config(),
            };
            if !file.exists() {
                return Err(format!("No existe {}", file.display()));
            }
            removed(remove_from_opencode(&file, name)?)
        }
    }
}

/// Borra el servidor; si estaba apagado, olvida lo que Tutti tenía apuntado.
pub fn delete(server: &Server, project: Option<&Path>) -> Outcome {
    if server.disabled {
        disabled::remove(server, project);
        return Ok(());
    }
    remove(server, project)
}

/// Su especificación; si está apagado, la guardada.
pub fn spec_of(server: &Server, project: Option<&Path>) -> Spec {
    server
        .disabled
        .then(|| disabled::find(server, project).map(|e| e.spec))
        .flatten()
        .unwrap_or_else(|| spec_from_config(&server.name, &server.config, server.agent))
}

/// Lo quita del agente y lo apunta para poder volver a encenderlo.
pub fn disable(server: &Server, project: Option<&Path>) -> Outcome {
    let spec = spec_from_config(&server.name, &server.config, server.agent);
    remove(server, project)?;
    disabled::add(server, &spec, project);
    Ok(())
}

pub fn enable(server: &Server, project: Option<&Path>) -> Outcome {
    let entry = disabled::find(server, project).ok_or("Ese servidor no estaba desactivado")?;
    if entry.locked {
        return Err("No se pudieron descifrar sus claves (se guardó con la app anterior o en otro equipo): edítalo para volver a escribirlas".to_owned());
    }
    add(entry.agent, &entry.spec, entry.scope, project)?;
    disabled::remove(server, project);
    Ok(())
}

/// Cambia un servidor en el mismo agente y alcance; si falla, deja el que estaba.
pub fn update(old: &Server, spec: &Spec, project: Option<&Path>) -> Outcome {
    validate(spec)?;
    if old.disabled {
        disabled::add(old, spec, project);
        return Ok(());
    }
    // `.mcp.json` se cambia en su sitio: el servidor no desaparece entre medias.
    if old.agent == Agent::Claude
        && old.scope == Scope::Shared
        && spec.name == old.name
        && let Some(project) = project
    {
        let file = project.join(".mcp.json");
        edit_servers(&file, &spec.name, Some(claude_entry(spec)))?;
        return mirror(project, &spec.name, None);
    }
    let previous = spec_from_config(&old.name, &old.config, old.agent);
    remove(old, project)?;
    add(old.agent, spec, old.scope, project).map_err(|failed| {
        match add(old.agent, &previous, old.scope, project) {
            Ok(()) => format!("{failed}\nSe ha dejado como estaba."),
            Err(e) => format!("{failed}\nY no se pudo restaurar el anterior: {e}"),
        }
    })
}

/// Qué copias cambia «Editar»: si está en `.mcp.json`, en el proyecto solo esa (y las globales).
pub fn edit_targets(group: &[Server]) -> Vec<Server> {
    let shared = group.iter().position(is_source);
    group
        .iter()
        .enumerate()
        .filter(|(i, s)| shared.is_none_or(|at| s.scope == Scope::Global || *i == at))
        .map(|(_, s)| s.clone())
        .collect()
}

/// Qué copias borra «Quitar»: las del espejo se van solas al quitarlo de `.mcp.json`.
pub fn remove_targets(group: &[Server]) -> Vec<Server> {
    let shared = group.iter().any(is_source);
    let mut out: Vec<Server> = group
        .iter()
        .filter(|s| {
            !(shared
                && matches!(s.agent, Agent::Agy | Agent::Codex)
                && s.scope != Scope::Global
                && !s.disabled)
        })
        .cloned()
        .collect();
    // Primero la fuente.
    out.sort_by_key(|s| !is_source(s));
    out
}

/// Un servidor de `.mcp.json`.
pub fn is_source(s: &Server) -> bool {
    s.agent == Agent::Claude && s.scope == Scope::Shared
}

/// Cómo está un agente respecto a `.mcp.json`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sync {
    Ok,
    Missing,
    Differs,
    Disabled,
    Unsupported,
    /// La app anterior se lo pasaba a OpenCode al abrirlo (no se escribe `opencode.json`); aquí aún no.
    Launch,
}

/// Cómo recibe cada agente instalado un servidor de `.mcp.json`.
pub fn follow(source: &Server, all: &[Server], installed: &[Agent]) -> Vec<(Agent, Sync)> {
    let spec = spec_from_config(&source.name, &source.config, Agent::Claude);
    installed
        .iter()
        .copied()
        .filter(|&a| a != Agent::Claude)
        .map(|agent| {
            if agent == Agent::Opencode {
                return (agent, Sync::Launch);
            }
            if agent == Agent::Codex && spec.remote && spec.sse {
                return (agent, Sync::Unsupported);
            }
            let copy = all.iter().find(|s| {
                s.agent == agent
                    && s.scope == Scope::Project
                    && s.name.eq_ignore_ascii_case(&source.name)
            });
            let state = match copy {
                None => Sync::Missing,
                Some(s) if s.disabled => Sync::Disabled,
                Some(s) => {
                    // El transporte solo cuenta en los que lo apuntan.
                    let mut theirs = spec_from_config(&s.name, &s.config, agent);
                    let mut mine = spec.clone();
                    theirs.name = mine.name.clone();
                    if !matches!(agent, Agent::Gemini | Agent::Qwen) {
                        theirs.sse = false;
                        mine.sse = false;
                    }
                    if theirs == mine {
                        Sync::Ok
                    } else {
                        Sync::Differs
                    }
                }
            };
            (agent, state)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        Spec {
            name: "srv".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "pkg".into()],
            env: [("K".to_owned(), "v".to_owned())].into(),
            ..Spec::default()
        }
    }

    #[test]
    fn commands_per_agent() {
        let line = |a| add_argv(a, &spec(), Scope::Global).join(" ");
        assert_eq!(
            line(Agent::Claude),
            "claude mcp add srv -s user -e K=v -- npx -y pkg"
        );
        assert_eq!(
            line(Agent::Gemini),
            "gemini mcp add -s user -e K=v srv npx -y pkg"
        );
        assert_eq!(
            line(Agent::Codex),
            "codex mcp add srv --env K=v -- npx -y pkg"
        );
        assert_eq!(
            line(Agent::Opencode),
            "opencode mcp add --global --env K=v srv -- npx -y pkg"
        );
        let mut bad = spec();
        bad.name = "a b".into();
        assert!(validate(&bad).is_err());
    }

    #[test]
    fn editing_a_broken_file_does_not_wipe_it() {
        let file = std::env::temp_dir().join(format!("tutti-mcp-bad-{}.json", std::process::id()));
        std::fs::write(&file, "{ roto").unwrap();
        assert!(edit_servers(&file, "a", Some(json!({}))).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ roto");
        let _ = std::fs::remove_file(file);
    }
}
