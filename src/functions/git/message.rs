//! El mensaje de commit (Conventional Commits) redactado por un agente sin interfaz; si ninguno
//! puede, se arma con reglas sobre los archivos preparados.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::run;
use crate::functions::ai::agents::{self, Agent};
use crate::functions::mcp;
use crate::functions::system::storage;
use crate::i18n::{t, tv};

/// Con esto basta para resumir el cambio.
const MAX_DIFF: usize = 24_000;
const TIMEOUT: Duration = Duration::from_secs(90);
const TYPES: [&str; 11] = [
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert",
];

/// Cómo se lanza cada agente para que conteste una vez y termine, por orden de preferencia.
fn headless(command: &str) -> Option<&'static str> {
    match command {
        "claude" | "gemini" => Some("-p"),
        "opencode" => Some("run"),
        "codex" => Some("exec"),
        "agy" => Some("--print"),
        _ => None,
    }
}

const ORDER: [&str; 5] = ["claude", "opencode", "gemini", "codex", "agy"];

pub fn prompt(diff: &str, recent: &str) -> String {
    let mut cut: String = diff.chars().take(MAX_DIFF).collect();
    if cut.len() < diff.len() {
        cut.push_str("\n[... diff recortado ...]");
    }
    let recent = match recent.trim() {
        "" => "(ninguno)",
        r => r,
    };
    format!(
        "Escribe el mensaje de commit para estos cambios usando Conventional Commits.\nFormato: <tipo>(<ámbito opcional>): <descripción>. Tipos: {}.\nReglas: UNA sola línea, de 72 caracteres como máximo, en imperativo y sin punto final; sin cuerpo. Usa el mismo idioma que los commits recientes. Responde SOLO con esa línea, sin comillas, sin bloques de código y sin explicaciones. No uses herramientas ni leas archivos: todo lo necesario está aquí.\n\nCommits recientes (para el estilo):\n{recent}\n\nCambios:\n{cut}",
        TYPES.join(", ")
    )
}

/// ¿Es «tipo(ámbito)!: descripción»?
fn conventional(line: &str) -> bool {
    let Some((head, what)) = line.split_once(": ") else {
        return false;
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let kind = match head.split_once('(') {
        Some((kind, scope)) if scope.len() > 1 && scope.ends_with(')') => kind,
        Some(_) => return false,
        None => head,
    };
    TYPES.contains(&kind) && !what.trim().is_empty()
}

/// Deja solo el título: quita comillas, bloques de código y la charla previa.
pub fn clean(raw: &str) -> Option<String> {
    raw.lines()
        .map(|l| l.trim().trim_matches(['"', '\'', '`']).trim())
        .find(|l| conventional(l))
        .map(|l| l.strip_suffix('.').unwrap_or(l).to_owned())
}

/// Sin IA: describe qué se toca a partir de «estado, ruta».
pub fn from_rules(files: &[(char, String)]) -> Option<String> {
    let docs = |p: &str| p.ends_with(".md") || p.starts_with("docs/");
    let test = |p: &str| p.contains("test");
    let (status, _) = files.first()?;
    let kind = if files.iter().all(|f| docs(&f.1)) {
        "docs"
    } else if files.iter().all(|f| test(&f.1)) {
        "test"
    } else if files.iter().any(|f| f.0 == 'A') {
        "feat"
    } else {
        "chore"
    };
    let same = files.iter().all(|f| f.0 == *status);
    let verb = t(match status {
        'A' if same => "m.cm.add",
        'D' if same => "m.cm.remove",
        'R' if same => "m.cm.rename",
        _ => "m.cm.update",
    });
    let what = if files.len() <= 3 {
        let names: Vec<&str> = files
            .iter()
            .map(|f| f.1.rsplit('/').next().unwrap_or(&f.1))
            .collect();
        names.join(", ")
    } else {
        tv("m.cm.files", &[("n", &files.len().to_string())])
    };
    Some(format!("{kind}: {verb} {what}"))
}

/// Un identificador aleatorio con forma de UUID v4, el que pide Claude para una sesión.
fn new_session_id() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        b = now.to_le_bytes();
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: Vec<String> = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        hex[0..4].concat(),
        hex[4..6].concat(),
        hex[6..8].concat(),
        hex[8..10].concat(),
        hex[10..16].concat()
    )
}

/// La sesión de Claude donde se redactan todos los mensajes de commit de este proyecto, para que no
/// salga un chat nuevo en el historial cada vez: su id y si ya se creó.
fn commit_session(root: &Path) -> (String, bool) {
    let key = format!("commit-session:{}", root.display());
    match storage::get(&key) {
        Some(saved) => match saved.strip_suffix(":started") {
            Some(id) => (id.to_owned(), true),
            None => (saved, false),
        },
        None => {
            let id = new_session_id();
            storage::set(&key, &id);
            (id, false)
        }
    }
}

fn remember_session(root: &Path, id: &str, started: bool) {
    let key = format!("commit-session:{}", root.display());
    storage::set(
        &key,
        &if started {
            format!("{id}:started")
        } else {
            id.to_owned()
        },
    );
}

/// Pide a Claude el mensaje en la sesión de commits: la crea la primera vez y después la reanuda.
/// Si la sesión ya no existe, empieza otra.
fn ask_in_session(
    agent: &Agent,
    flag: &str,
    prompt: &str,
    root: &Path,
    cancel: &AtomicBool,
) -> Option<String> {
    let (id, started) = commit_session(root);
    let args = |started: bool, id: &str| {
        let option = if started { "--resume" } else { "--session-id" };
        vec![option.to_owned(), id.to_owned()]
    };
    let mut answer = ask(agent, flag, prompt, &args(started, &id), root, cancel);
    if answer.is_none() && started && !cancel.load(Ordering::Relaxed) {
        let fresh = new_session_id();
        answer = ask(agent, flag, prompt, &args(false, &fresh), root, cancel);
        if answer.is_some() {
            remember_session(root, &fresh, true);
        }
    } else if answer.is_some() && !started {
        remember_session(root, &id, true);
    }
    answer
}

/// Lanza el agente y espera su respuesta; `None` si falla, tarda demasiado o se cancela.
fn ask(
    agent: &Agent,
    flag: &str,
    prompt: &str,
    extra: &[String],
    root: &Path,
    cancel: &AtomicBool,
) -> Option<String> {
    let mut child = crate::functions::system::bundle::quiet(&mut Command::new(&agent.path))
        .arg(flag)
        .arg(prompt)
        .args(extra)
        .current_dir(root)
        .env("PATH", mcp::extended_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success().then(|| reader.join().ok()).flatten(),
            Ok(None) if started.elapsed() < TIMEOUT && !cancel.load(Ordering::Relaxed) => {
                std::thread::sleep(Duration::from_millis(100));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Lo que entraría en el commit: lo preparado o, sin nada preparado, todo (como hace el botón
/// Commit). No toca el índice. Devuelve las diferencias y los «estado, ruta».
fn changes(root: &Path) -> Result<(String, Vec<(char, String)>), String> {
    let parse = |names: String| -> Vec<(char, String)> {
        names
            .lines()
            .filter_map(|l| {
                let mut parts = l.split('\t');
                let status = parts.next()?.chars().next()?;
                Some((status, parts.next_back()?.to_owned()))
            })
            .collect()
    };
    let staged = run(root, &["diff", "--cached"])?;
    if !staged.trim().is_empty() {
        let names = run(root, &["diff", "--cached", "--name-status"])?;
        return Ok((staged, parse(names)));
    }
    let mut diff = run(root, &["diff"])?;
    let mut files = parse(run(root, &["diff", "--name-status"])?);
    // De los nuevos sin seguimiento solo se manda el nombre.
    let new = run(root, &["ls-files", "--others", "--exclude-standard"])?;
    for path in new.lines().filter(|l| !l.is_empty()) {
        diff.push_str(&format!("\nArchivo nuevo: {path}"));
        files.push(('A', path.to_owned()));
    }
    Ok((diff, files))
}

/// El mensaje y quién lo escribió. Tarda: va en otro hilo.
pub fn suggest(root: &Path, cancel: &AtomicBool) -> Result<(String, String), String> {
    let (diff, files) = changes(root)?;
    if files.is_empty() {
        return Err(t("m.cm.noChanges").to_owned());
    }
    // En un repositorio sin commits no hay historial: no es un fallo.
    let recent = run(root, &["log", "-8", "--format=%s"]).unwrap_or_default();
    let prompt = prompt(&diff, &recent);
    let installed = agents::detect();
    for command in ORDER {
        let (Some(agent), Some(flag)) = (
            installed.iter().find(|a| a.command == command),
            headless(command),
        ) else {
            continue;
        };
        let answer = if command == "claude" {
            ask_in_session(agent, flag, &prompt, root, cancel)
        } else {
            ask(agent, flag, &prompt, &[], root, cancel)
        };
        if cancel.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        if let Some(message) = answer.as_deref().and_then(clean) {
            return Ok((message, agent.name.clone()));
        }
    }
    from_rules(&files)
        .map(|m| (m, t("m.autoRules").to_owned()))
        .ok_or_else(|| t("m.cm.failed").to_owned())
}

#[cfg(test)]
#[path = "../../../tests/functions/git/message.rs"]
mod tests;
