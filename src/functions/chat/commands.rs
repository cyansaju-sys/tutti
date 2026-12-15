//! Comandos «/» propios: un Markdown por comando en `.agents/commands` o `.tutti/commands` del
//! proyecto (o en `~/.agents/commands`). Valen para todos los agentes: Tutti los lista junto a los del
//! agente y, al enviar, cambia «/nombre argumentos» por el texto del archivo.

use std::path::{Path, PathBuf};

use super::Slash;
use crate::functions::tutti;

/// Donde se buscan, de más a menos prioridad: si un nombre está en dos, gana la primera.
fn dirs(project: &Path) -> Vec<PathBuf> {
    vec![
        project.join(".agents").join("commands"),
        tutti::tutti_dir(project).join("commands"),
        crate::functions::mcp::home()
            .join(".agents")
            .join("commands"),
    ]
}

/// Un valor de la cabecera (`description:`, `argument-hint:`) y el cuerpo del Markdown.
fn parts(text: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = text.strip_prefix("---") else {
        return (Vec::new(), text);
    };
    let Some((head, body)) = rest.split_once("\n---") else {
        return (Vec::new(), text);
    };
    let fields = head
        .lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| {
            let v = v.trim().trim_matches(['"', '\'']);
            (k.trim().to_owned(), v.to_owned())
        })
        .collect();
    let body = body.split_once('\n').map_or("", |(_, b)| b);
    (fields, body)
}

fn field<'a>(fields: &'a [(String, String)], key: &str) -> &'a str {
    fields
        .iter()
        .find(|(k, _)| k == key)
        .map_or("", |(_, v)| v.as_str())
}

/// Las líneas «# clave: valor» o «// clave: valor» del principio de un script.
fn comment_fields(text: &str) -> Vec<(String, String)> {
    text.lines()
        .take(8)
        .filter_map(|l| {
            let l = l.trim().trim_start_matches(['#', '/']).trim();
            let (k, v) = l.split_once(':')?;
            matches!(k, "description" | "argument-hint")
                .then(|| (k.to_owned(), v.trim().to_owned()))
        })
        .collect()
}

/// Los comandos de esas carpetas, sin repetir nombres.
fn list_in(dirs: &[PathBuf]) -> Vec<Slash> {
    let mut out: Vec<Slash> = Vec::new();
    for dir in dirs {
        for (file, path, is_dir) in tutti::list(dir) {
            let script = SCRIPTS
                .iter()
                .find_map(|ext| file.strip_suffix(&format!(".{ext}")));
            let Some(name) = file.strip_suffix(".md").or(script) else {
                continue;
            };
            if is_dir || name.is_empty() || name.contains(char::is_whitespace) {
                continue;
            }
            if out.iter().any(|c| c.name == name) {
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap_or_default();
            // Un script la lleva en sus primeros comentarios: «# description: …».
            let (fields, _) = if script.is_some() {
                (comment_fields(&text), "")
            } else {
                parts(&text)
            };
            out.push(Slash {
                name: name.to_owned(),
                description: field(&fields, "description").to_owned(),
                hint: field(&fields, "argument-hint").to_owned(),
            });
        }
    }
    out
}

/// Los comandos propios del proyecto.
pub fn list(project: &Path) -> Vec<Slash> {
    list_in(&dirs(project))
}

/// El texto que se manda en lugar de «/nombre argumentos», o `None` si no es un comando propio.
fn expand_in(dirs: &[PathBuf], text: &str) -> Option<String> {
    let rest = text.strip_prefix('/')?;
    let (name, args) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(n, a)| (n, a.trim()));
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    let file = dirs
        .iter()
        .map(|d| d.join(format!("{name}.md")))
        .find(|f| f.is_file())?;
    let content = std::fs::read_to_string(file).ok()?;
    let body = parts(&content).1.trim();
    Some(if body.contains("$ARGUMENTS") {
        body.replace("$ARGUMENTS", args)
    } else if args.is_empty() {
        body.to_owned()
    } else {
        format!("{body}\n\n{args}")
    })
}

pub fn expand(project: &Path, text: &str) -> Option<String> {
    expand_in(&dirs(project), text)
}

/// Lo que contesta un script: texto para el agente y/o una nota que solo se ve en el chat.
#[derive(Default, Debug, PartialEq)]
pub struct Outcome {
    pub send: Option<String>,
    pub message: Option<String>,
    pub error: Option<String>,
    /// Solo de los hooks de un mod: el mensaje reescrito antes de enviarlo.
    pub text: Option<String>,
    /// Solo de los hooks de un mod: el motivo por el que no se envía.
    pub block: Option<String>,
}

/// Un comando hecho con un script (`.py`, `.js`, `.mjs` o `.sh`), que puede cambiar el chat.
pub struct Script {
    file: PathBuf,
    args: String,
    name: String,
}

/// El programa que lanza cada tipo de script.
fn interpreter(file: &Path) -> Option<std::ffi::OsString> {
    Some(match file.extension()?.to_str()? {
        "py" if cfg!(windows) => "python".into(),
        "py" => "python3".into(),
        "js" | "mjs" => crate::functions::system::bundle::node(),
        "sh" => "sh".into(),
        _ => return None,
    })
}

const SCRIPTS: [&str; 4] = ["py", "js", "mjs", "sh"];
/// Un script que tarda más se corta.
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

fn script_in(dirs: &[PathBuf], text: &str) -> Option<Script> {
    let rest = text.strip_prefix('/')?;
    let (name, args) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(n, a)| (n, a.trim()));
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    // Una carpeta con el mismo nombre y un `.md` mandan antes que un script de otra más lejana.
    for dir in dirs {
        if dir.join(format!("{name}.md")).is_file() {
            return None;
        }
        let found = SCRIPTS
            .iter()
            .map(|ext| dir.join(format!("{name}.{ext}")))
            .find(|f| f.is_file());
        if let Some(file) = found {
            return Some(Script {
                file,
                args: args.to_owned(),
                name: name.to_owned(),
            });
        }
    }
    None
}

impl Script {
    /// Un script suelto, como los de los mods.
    pub(super) fn of(file: PathBuf) -> Self {
        let name = file
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        Self {
            file,
            args: String::new(),
            name,
        }
    }
}

/// ¿Es un archivo que se sabe ejecutar?
pub(super) fn runnable(file: &Path) -> bool {
    interpreter(file).is_some()
}

/// El script que corresponde a «/nombre argumentos», si lo hay.
pub fn script(project: &Path, text: &str) -> Option<Script> {
    script_in(&dirs(project), text)
}

/// La salida del script: un JSON con `send`, `message` y `error`, o texto suelto, que se manda.
/// `plain`: si no es un JSON, el texto se manda al agente (los comandos); los hooks lo ignoran.
fn parse(output: &str, plain: bool) -> Outcome {
    let text = |v: &serde_json::Value, key: &str| {
        v[key]
            .as_str()
            .map(str::to_owned)
            .filter(|s| !s.trim().is_empty())
    };
    match serde_json::from_str::<serde_json::Value>(output.trim()) {
        Ok(v) if v.is_object() => Outcome {
            send: text(&v, "send"),
            message: text(&v, "message"),
            error: text(&v, "error"),
            text: text(&v, "text"),
            block: text(&v, "block"),
        },
        _ => Outcome {
            send: Some(output.trim().to_owned()).filter(|s| plain && !s.is_empty()),
            ..Outcome::default()
        },
    }
}

/// Lee una tubería entera en otro hilo, para no bloquear al script si escribe mucho.
fn drain(pipe: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_string(&mut text);
        }
        text
    })
}

impl Script {
    /// Lo ejecuta en otro hilo. Recibe por la entrada estándar un JSON con `command`, `args`,
    /// `project` y `agent`, y corre en la carpeta del proyecto.
    pub fn run(
        self,
        project: &Path,
        agent: &str,
        wake: Option<crate::functions::editor::lsp::Wake>,
    ) -> std::sync::mpsc::Receiver<Outcome> {
        let (send, receive) = std::sync::mpsc::channel();
        let input = serde_json::json!({
            "command": self.name,
            "args": self.args,
            "project": project,
            "agent": agent,
        })
        .to_string();
        let project = project.to_path_buf();
        std::thread::spawn(move || {
            let outcome = self.execute(&project, &input, true);
            let _ = send.send(outcome);
            if let Some(wake) = wake {
                wake();
            }
        });
        receive
    }

    pub(super) fn execute(&self, project: &Path, input: &str, plain: bool) -> Outcome {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let failed = |e: String| Outcome {
            error: Some(e),
            ..Outcome::default()
        };
        let Some(program) = interpreter(&self.file) else {
            return failed(self.name.clone());
        };
        let mut command = Command::new(program);
        command
            .arg(&self.file)
            .current_dir(project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match crate::functions::system::bundle::quiet(&mut command).spawn() {
            Ok(child) => child,
            Err(e) => return failed(format!("{}: {e}", self.name)),
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
        let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
        let start = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if start.elapsed() < TIMEOUT => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        let (out, err) = (
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        );
        match status {
            Some(status) if status.success() => parse(&out, plain),
            Some(_) => failed(format!("{}: {}", self.name, err.trim())),
            None => failed(format!("{}: timeout", self.name)),
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/commands.rs"]
mod tests;
