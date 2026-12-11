//! Dar formato a un archivo al guardarlo: el formateador del lenguaje si está instalado y, si no, lo
//! mínimo (sin espacios al final de las líneas y con salto de línea final).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::functions::system::prefs;

/// Lo que tarda como mucho un formateador antes de dejarlo.
const LIMIT: Duration = Duration::from_secs(5);

/// El formateador que toca a este archivo: el programa y sus argumentos.
fn tool(path: &Path) -> Option<(PathBuf, Vec<String>)> {
    let ext = path.extension()?.to_str()?;
    let file = path.display().to_string();
    let (name, args): (&str, Vec<String>) = match ext {
        "rs" => (
            "rustfmt",
            vec!["--edition".into(), edition(path).unwrap_or("2021").into()],
        ),
        "go" => ("gofmt", vec![]),
        "py" => ("black", vec!["-q".into(), "-".into()]),
        "sh" | "bash" => ("shfmt", vec![]),
        "c" | "h" | "cc" | "cpp" | "hpp" => {
            ("clang-format", vec![format!("--assume-filename={file}")])
        }
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "json" | "jsonc" | "css" | "scss"
        | "less" | "html" | "md" | "yml" | "yaml" => {
            return Some((prettier(path)?, vec![format!("--stdin-filepath={file}")]));
        }
        _ => return None,
    };
    Some((prefs::resolve_executable(name)?, args))
}

/// `prettier` del proyecto (`node_modules/.bin`) o el del sistema.
fn prettier(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .map(|dir| dir.join("node_modules/.bin/prettier"))
        .find(|bin| bin.is_file())
        .or_else(|| prefs::resolve_executable("prettier"))
}

/// La edición de Rust del `Cargo.toml` más cercano.
fn edition(path: &Path) -> Option<&'static str> {
    let manifest = path
        .ancestors()
        .map(|dir| dir.join("Cargo.toml"))
        .find(|m| m.is_file())?;
    let text = std::fs::read_to_string(manifest).ok()?;
    ["2015", "2018", "2021", "2024"]
        .into_iter()
        .find(|year| text.contains(&format!("edition = \"{year}\"")))
}

/// Sin espacios al final de las líneas y con un único salto final. Los Markdown se dejan como
/// están: dos espacios al final son un salto de línea.
pub fn tidy(path: &Path, text: &str) -> String {
    if text.is_empty() || path.extension().is_some_and(|e| e == "md") {
        return text.to_owned();
    }
    let mut out: String = text
        .split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    let end = out.trim_end_matches('\n').len();
    out.truncate(end);
    out.push('\n');
    out
}

fn run_tool(program: &Path, args: &[String], cwd: &Path, text: &str) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let input = text.to_owned();
    // Se escribe aparte: con un archivo grande, esperar a que acabe antes de leer bloquearía.
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        stdout.read_to_string(&mut out).ok().map(|_| out)
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait().ok()? {
            Some(status) => break status,
            None if start.elapsed() > LIMIT => {
                let _ = child.kill();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let _ = writer.join();
    let out = reader.join().ok()??;
    (status.success() && !out.trim().is_empty()).then_some(out)
}

/// El texto con formato. Bloquea mientras corre el formateador: se llama desde un hilo.
pub fn format(path: &Path, text: &str) -> String {
    let cwd = path.parent().unwrap_or(Path::new("."));
    let formatted = tool(path).and_then(|(program, args)| run_tool(&program, &args, cwd, text));
    tidy(path, formatted.as_deref().unwrap_or(text))
}

#[cfg(test)]
#[path = "../../../tests/functions/editor/format.rs"]
mod tests;
