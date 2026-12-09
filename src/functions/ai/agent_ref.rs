//! Cómo se le escribe a un agente una referencia a un archivo o a un trozo suyo, como en la app
//! anterior: la escribe en su prompt sin enviarla.

use std::path::Path;

/// Hasta cuántas líneas se pega el código; más largo va solo la referencia (el agente lee el archivo).
const MAX_SNIPPET_LINES: usize = 200;
/// Agentes que entienden «@ruta» para adjuntar un archivo; los demás reciben la ruta tal cual.
const AT_REF: [&str; 5] = ["claude", "opencode", "gemini", "codex", "agy"];

/// La ruta relativa a la raíz del proyecto, como la entiende el agente.
pub fn reference(command: &str, root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let rel = rel.to_string_lossy().replace('\\', "/");
    let quoted = if rel.contains(char::is_whitespace) {
        format!("\"{rel}\"")
    } else {
        rel
    };
    if AT_REF.contains(&command) {
        format!("@{quoted}")
    } else {
        quoted
    }
}

/// «ruta:12-30» y, si no es muy largo, el trozo en un bloque de código.
pub fn selection(
    command: &str,
    root: &Path,
    path: &Path,
    (first, last): (usize, usize),
    code: &str,
) -> String {
    let mut text = reference(command, root, path);
    if first == last {
        text.push_str(&format!(":{first}"));
    } else {
        text.push_str(&format!(":{first}-{last}"));
    }
    let code = code.trim_end();
    if code.is_empty() || code.lines().count() > MAX_SNIPPET_LINES {
        return text + " ";
    }
    let fence = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    format!("{text}\n```{fence}\n{code}\n```\n")
}

#[cfg(test)]
#[path = "../../../tests/functions/ai/agent_ref.rs"]
mod tests;
