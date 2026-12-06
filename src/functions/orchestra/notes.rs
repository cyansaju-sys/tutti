//! Pizarra compartida del proyecto (`.tutti/notes.md`): decisiones que afectan a varios agentes.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::functions::tutti;

const HEADER: &str = "# Notas compartidas\n\nDecisiones que los agentes dejan para los demás (las escriben con post_note).\n\n";
const MAX_NOTE: usize = 4000;

fn file(project: &Path) -> PathBuf {
    tutti::tutti_dir(project).join("notes.md")
}

/// La fecha y hora locales.
fn now() -> String {
    Command::new("date")
        .arg("+%Y-%m-%d %H:%M")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// «- fecha · autor: texto», con las líneas siguientes sangradas para que sigan siendo parte.
fn format_note(when: &str, author: &str, text: &str) -> String {
    let body: String = text.trim().chars().take(MAX_NOTE).collect();
    format!("- {when} · {author}: {}\n", body.replace('\n', "\n  "))
}

pub fn append(project: &Path, author: &str, text: &str) -> Result<(), String> {
    tutti::ensure_dir(project, "")?;
    let file = file(project);
    let header = if file.exists() { "" } else { HEADER };
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .map_err(|e| e.to_string())?;
    let entry = format!("{header}{}", format_note(&now(), author, text));
    out.write_all(entry.as_bytes()).map_err(|e| e.to_string())
}

/// Las últimas `limit` notas, de la más antigua a la más reciente.
pub fn read(project: &Path, limit: usize) -> Vec<String> {
    let text = std::fs::read_to_string(file(project)).unwrap_or_default();
    let mut notes: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(first) = line.strip_prefix("- ") {
            notes.push(first.to_owned());
        } else if let Some(more) = line.strip_prefix("  ")
            && let Some(last) = notes.last_mut()
        {
            last.push('\n');
            last.push_str(more);
        }
    }
    notes.split_off(notes.len().saturating_sub(limit.max(1)))
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/notes.rs"]
mod tests;
