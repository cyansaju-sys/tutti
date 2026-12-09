//! Ejecuta los hooks `PostFileSave`: un hilo mira los archivos del proyecto (solo si está
//! autorizado y tiene alguno) y, al cambiar uno, corre su comando o pide algo al agente.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use super::hooks::{self, Hook};
use crate::functions::mcp;
use crate::i18n::tv;

const EVERY: Duration = Duration::from_secs(1);
/// Tras correr un hook sobre un archivo se ignoran sus cambios un momento: así un hook que lo
/// reescribe no se dispara a sí mismo.
const QUIET: Duration = Duration::from_millis(2500);
const DEFAULT_TIMEOUT: u64 = 60;
const IGNORED: [&str; 11] = [
    ".git",
    "node_modules",
    ".tutti",
    "out",
    "dist",
    "build",
    "release",
    "coverage",
    ".next",
    "__pycache__",
    "target",
];
/// Tope de archivos que se miran, para no ahogarse en un árbol enorme.
const MAX_FILES: usize = 20_000;

#[derive(Debug, PartialEq)]
pub enum Event {
    Notice {
        error: bool,
        text: String,
    },
    /// Algo que escribir al agente abierto.
    Agent {
        name: String,
        prompt: String,
    },
}

/// ¿La expresión (sobre la ruta relativa) acepta este archivo? Sin ella, todos; una inválida, ninguno.
pub fn matches(matcher: &str, rel: &str) -> bool {
    matcher.is_empty()
        || fancy_regex::Regex::new(matcher).is_ok_and(|r| r.is_match(rel).unwrap_or(false))
}

fn snapshot(dir: &Path, root: &Path, found: &mut HashMap<String, SystemTime>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if found.len() >= MAX_FILES {
            return;
        }
        let name = entry.file_name();
        if IGNORED.iter().any(|i| name == *i) || name == ".venv" {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            snapshot(&path, root, found);
        } else if kind.is_file()
            && let Ok(modified) = entry.metadata().and_then(|m| m.modified())
            && let Ok(rel) = path.strip_prefix(root)
        {
            found.insert(rel.to_string_lossy().replace('\\', "/"), modified);
        }
    }
}

/// Los encendidos que se pueden ejecutar, con su definición completa (se releen cada vez).
fn runnable(project: &Path) -> Vec<(Hook, Value)> {
    hooks::load(&super::tutti_dir(project).join("hooks"))
        .into_iter()
        .filter(|h| h.enabled && h.supported)
        .filter_map(|h| {
            let raw = hooks::read(&h.file, h.index)?;
            Some((h, raw))
        })
        .collect()
}

/// Corre el comando en la raíz, con el contexto en JSON por la entrada. Devuelve el final del error.
pub fn run_command(
    project: &Path,
    name: &str,
    command: &str,
    rel: &str,
    timeout: Duration,
) -> Result<(), String> {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    let mut child = crate::functions::system::bundle::quiet(&mut Command::new(shell))
        .arg(flag)
        .arg(command)
        .current_dir(project)
        .env("PATH", mcp::extended_path())
        .env("TUTTI_HOOK_FILE", rel)
        .env("TUTTI_PROJECT", project)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = json!({
            "hook": name,
            "trigger": "PostFileSave",
            "file": rel,
            "path": project.join(rel),
            "project": project,
        });
        // El comando puede no leer la entrada: no es un fallo.
        let _ = stdin.write_all(input.to_string().as_bytes());
    }
    // Se lee mientras corre, para que no se llene la tubería y se quede parado.
    let errors = Arc::new(Mutex::new(String::new()));
    if let Some(mut stderr) = child.stderr.take() {
        let errors = errors.clone();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stderr.read_to_end(&mut text);
            if let Ok(mut errors) = errors.lock() {
                *errors = String::from_utf8_lossy(&text).into_owned();
            }
        });
    }
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if !timeout.is_zero() && started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("> {} s", timeout.as_secs()));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    if status.success() {
        return Ok(());
    }
    std::thread::sleep(Duration::from_millis(50));
    let errors = errors.lock().map(|e| e.clone()).unwrap_or_default();
    let lines: Vec<&str> = errors.trim().lines().collect();
    let tail = lines[lines.len().saturating_sub(2)..].join(" ");
    let tail: String = tail.chars().take(200).collect();
    Err(if tail.is_empty() {
        status.to_string()
    } else {
        tail
    })
}

/// Qué hooks están corriendo o acaban de correr, por hook y archivo.
#[derive(Default)]
struct Guard {
    running: HashSet<String>,
    quiet: HashMap<String, Instant>,
}

impl Guard {
    fn enter(&mut self, key: &str) -> bool {
        let quiet = self.quiet.get(key).is_some_and(|at| at.elapsed() < QUIET);
        !quiet && self.running.insert(key.to_owned())
    }

    fn leave(&mut self, key: &str) {
        self.running.remove(key);
        self.quiet.insert(key.to_owned(), Instant::now());
    }
}

fn fire(project: &Path, rel: &str, guard: &Arc<Mutex<Guard>>, events: &Sender<Event>) {
    for (hook, raw) in runnable(project) {
        if !matches(&hook.matcher, rel) {
            continue;
        }
        let key = format!("{}:{}:{rel}", hook.file.display(), hook.index);
        if !guard.lock().is_ok_and(|mut g| g.enter(&key)) {
            continue;
        }
        let timeout = raw["timeout"].as_u64().unwrap_or(DEFAULT_TIMEOUT);
        if hook.action == "agent" {
            let prompt = raw["action"]["prompt"].as_str().unwrap_or_default();
            let _ = events.send(Event::Agent {
                name: hook.name.clone(),
                prompt: format!("{prompt}\n\n({}: {rel})", crate::i18n::t("m.hooks.file")),
            });
            if let Ok(mut g) = guard.lock() {
                g.leave(&key);
            }
            continue;
        }
        let command = raw["action"]["command"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let (project, rel) = (project.to_path_buf(), rel.to_owned());
        let (guard, events) = (guard.clone(), events.clone());
        std::thread::spawn(move || {
            let timeout = Duration::from_secs(timeout);
            let result = run_command(&project, &hook.name, &command, &rel, timeout);
            if let Ok(mut g) = guard.lock() {
                g.leave(&key);
            }
            let notice = match result {
                Ok(()) => Event::Notice {
                    error: false,
                    text: tv("m.hooks.done", &[("name", &hook.name)]),
                },
                Err(e) => Event::Notice {
                    error: true,
                    text: tv("m.hooks.failed", &[("name", &hook.name), ("error", &e)]),
                },
            };
            let _ = events.send(notice);
        });
    }
}

/// El hilo que vigila. Se le dice qué proyecto mirar y se recoge lo que haya pasado.
pub struct Watcher {
    project: Arc<Mutex<Option<PathBuf>>>,
    events: Receiver<Event>,
}

impl Watcher {
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let project = Arc::new(Mutex::new(None::<PathBuf>));
        let (send, events) = channel();
        let (inner, events_out) = channel::<Event>();
        // Reenvía despertando la interfaz.
        std::thread::spawn(move || {
            for event in events_out {
                if send.send(event).is_err() {
                    return;
                }
                wake();
            }
        });
        let watched = Arc::downgrade(&project);
        std::thread::spawn(move || {
            let guard = Arc::new(Mutex::new(Guard::default()));
            let mut seen: Option<(PathBuf, HashMap<String, SystemTime>)> = None;
            loop {
                std::thread::sleep(EVERY);
                // Sin nadie que lo use, el hilo termina.
                let Some(watched) = watched.upgrade() else {
                    return;
                };
                let current = watched.lock().ok().and_then(|p| p.clone());
                let Some(root) =
                    current.filter(|p| hooks::is_trusted(p) && !runnable(p).is_empty())
                else {
                    seen = None;
                    continue;
                };
                let mut now = HashMap::new();
                snapshot(&root, &root, &mut now);
                if let Some((before_root, before)) = &seen
                    && *before_root == root
                {
                    for (rel, modified) in &now {
                        if before.get(rel) != Some(modified) {
                            fire(&root, rel, &guard, &inner);
                        }
                    }
                }
                seen = Some((root, now));
            }
        });
        Self { project, events }
    }

    pub fn watch(&self, project: Option<&Path>) {
        if let Ok(mut current) = self.project.lock()
            && current.as_deref() != project
        {
            *current = project.map(Path::to_path_buf);
        }
    }

    pub fn take(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/tutti/hook_run.rs"]
mod tests;
