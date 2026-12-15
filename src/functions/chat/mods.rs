//! Los mods: scripts (`.py`, `.js`, `.mjs`, `.sh`) en `.agents/mods`, `.tutti/mods` o
//! `~/.agents/mods` que se ejecutan solos con los eventos del chat y pueden cambiarlo. Valen para
//! todos los agentes.
//!
//! Un mod dice qué escucha en un comentario de sus primeras líneas: `# hooks: send, done`.
//! - `send`: antes de mandar un mensaje del usuario. Recibe `text`; puede devolver `text` (el
//!   mensaje reescrito) o `block` (el motivo para no enviarlo).
//! - `done`: al acabar una respuesta del agente. Recibe `reply`; puede devolver `send` (un mensaje
//!   de seguimiento para el agente).
//!
//! Todos reciben por la entrada estándar un JSON con `event`, `project`, `agent`, `mode` y
//! `session`, y contestan con un JSON que puede llevar además `message` (una nota en el chat) y
//! `error`. Lo que no es un JSON se ignora.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::commands::{Outcome, Script, runnable};
use crate::functions::editor::lsp::Wake;

/// Los eventos que un mod puede escuchar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Send,
    Done,
}

impl Event {
    fn id(self) -> &'static str {
        match self {
            Event::Send => "send",
            Event::Done => "done",
        }
    }
}

/// Lo que se cuenta al mod de cada evento.
pub struct Context<'a> {
    pub project: &'a Path,
    pub agent: &'a str,
    pub mode: &'a str,
    pub session: Option<&'a str>,
    /// `send`: el mensaje que va a salir.
    pub text: &'a str,
    /// `done`: lo último que contestó el agente.
    pub reply: &'a str,
}

/// De más a menos prioridad: un nombre repetido solo cuenta en la primera.
fn dirs(project: &Path) -> Vec<PathBuf> {
    vec![
        project.join(".agents").join("mods"),
        crate::functions::tutti::tutti_dir(project).join("mods"),
        crate::functions::mcp::home().join(".agents").join("mods"),
    ]
}

/// Los eventos de la cabecera de un mod (`# hooks: send, done`).
fn listens(text: &str) -> Vec<String> {
    text.lines()
        .take(8)
        .filter_map(|l| {
            let l = l.trim().trim_start_matches(['#', '/']).trim();
            l.strip_prefix("hooks:").or_else(|| l.strip_prefix("hook:"))
        })
        .flat_map(|v| v.split([',', ' ']).filter(|e| !e.is_empty()))
        .map(str::to_lowercase)
        .collect()
}

fn find_in(dirs: &[PathBuf], event: Event) -> Vec<Script> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for dir in dirs {
        let mut files: Vec<_> = crate::functions::tutti::list(dir)
            .into_iter()
            .filter(|(_, path, is_dir)| !is_dir && runnable(path))
            .collect();
        files.sort();
        for (file, path, _) in files {
            if seen.contains(&file) {
                continue;
            }
            seen.push(file);
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if listens(&text).iter().any(|e| e == event.id()) {
                out.push(Script::of(path));
            }
        }
    }
    out
}

/// Los avisos de todos los mods, juntos.
fn join(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a}\n\n{b}")),
        (a, b) => a.or(b),
    }
}

fn run_in(scripts: &[Script], event: Event, context: &Context) -> Outcome {
    let mut text = context.text.to_owned();
    let mut total = Outcome::default();
    for script in scripts {
        let input = json!({
            "event": event.id(),
            "project": context.project,
            "agent": context.agent,
            "mode": context.mode,
            "session": context.session,
            "text": text,
            "reply": context.reply,
        })
        .to_string();
        let outcome = script.execute(context.project, &input, false);
        if let Some(rewritten) = outcome.text {
            text = rewritten;
            total.text = Some(text.clone());
        }
        total.message = join(total.message, outcome.message);
        total.error = join(total.error, outcome.error);
        total.send = join(total.send, outcome.send);
        if outcome.block.is_some() {
            total.block = outcome.block;
            break;
        }
    }
    total
}

/// Lanza en otro hilo los mods de `event`, uno tras otro (cada uno ve el texto ya reescrito por el
/// anterior). `None` si ninguno lo escucha.
pub fn run(
    event: Event,
    context: &Context,
    wake: Option<Wake>,
) -> Option<std::sync::mpsc::Receiver<Outcome>> {
    let scripts = find_in(&dirs(context.project), event);
    if scripts.is_empty() {
        return None;
    }
    let (send, receive) = std::sync::mpsc::channel();
    let owned = (
        context.project.to_path_buf(),
        context.agent.to_owned(),
        context.mode.to_owned(),
        context.session.map(str::to_owned),
        context.text.to_owned(),
        context.reply.to_owned(),
    );
    std::thread::spawn(move || {
        let context = Context {
            project: &owned.0,
            agent: &owned.1,
            mode: &owned.2,
            session: owned.3.as_deref(),
            text: &owned.4,
            reply: &owned.5,
        };
        let outcome = run_in(&scripts, event, &context);
        let _ = send.send(outcome);
        if let Some(wake) = wake {
            wake();
        }
    });
    Some(receive)
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/mods.rs"]
mod tests;
