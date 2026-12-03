//! Lo que está mal en el proyecto. La app no analiza código: cuenta los conflictos de fusión
//! y los JSON abiertos con errores de sintaxis, como la app anterior.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub path: PathBuf,
    pub message: String,
    pub line: Option<usize>,
    /// Aviso en vez de error.
    pub warning: bool,
}

/// `conflicts` son los archivos que git marca; `open`, los que hay en el editor con su texto.
pub fn find<'a>(
    conflicts: &[PathBuf],
    open: impl Iterator<Item = (&'a Path, &'a str)>,
) -> Vec<Problem> {
    let mut out: Vec<Problem> = conflicts
        .iter()
        .map(|path| Problem {
            path: path.clone(),
            message: "Conflicto de fusión sin resolver".into(),
            line: None,
            warning: false,
        })
        .collect();
    for (path, text) in open {
        if let Some(line) = text.lines().position(|l| l.starts_with("<<<<<<< ")) {
            if !conflicts.iter().any(|c| c == path) {
                out.push(Problem {
                    path: path.to_path_buf(),
                    message: "Quedan marcas de conflicto".into(),
                    line: Some(line + 1),
                    warning: false,
                });
            }
        } else if path.extension().is_some_and(|e| e == "json")
            && let Some((message, line)) = json_error(text)
        {
            out.push(Problem {
                path: path.to_path_buf(),
                message,
                line: Some(line),
                warning: false,
            });
        }
    }
    out
}

/// Error de sintaxis y su línea. Se admiten comentarios y comas finales (tsconfig, VS Code).
fn json_error(text: &str) -> Option<(String, usize)> {
    if text.trim().is_empty() {
        return None;
    }
    let error = serde_json::from_str::<serde::de::IgnoredAny>(&relax(text)).err()?;
    let message = error.to_string();
    let message = message.split(" at line ").next().unwrap_or_default();
    Some((format!("JSON no válido: {message}"), error.line()))
}

/// Cambia comentarios y comas finales por espacios, sin mover las líneas.
fn relax(text: &str) -> String {
    let mut out: Vec<char> = text.chars().collect();
    let mut i = 0;
    // Posición de la última coma a la que aún no ha seguido ningún valor.
    let mut comma = None;
    while i < out.len() {
        match (out[i], out.get(i + 1).copied()) {
            ('"', _) => {
                comma = None;
                i += 1;
                while i < out.len() && out[i] != '"' {
                    i += if out[i] == '\\' { 2 } else { 1 };
                }
            }
            ('/', Some('/')) => {
                while i < out.len() && out[i] != '\n' {
                    out[i] = ' ';
                    i += 1;
                }
                continue;
            }
            ('/', Some('*')) => {
                let end = (i + 2..out.len().saturating_sub(1))
                    .find(|&j| out[j] == '*' && out[j + 1] == '/')
                    .map_or(out.len(), |j| j + 2);
                for c in &mut out[i..end] {
                    if *c != '\n' {
                        *c = ' ';
                    }
                }
                i = end;
                continue;
            }
            (',', _) => comma = Some(i),
            ('}' | ']', _) => {
                if let Some(c) = comma.take() {
                    out[c] = ' ';
                }
            }
            (c, _) if !c.is_whitespace() => comma = None,
            _ => {}
        }
        i += 1;
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, text: &str) -> Vec<Problem> {
        find(&[], std::iter::once((Path::new(name), text)))
    }

    #[test]
    fn json_with_comments_and_trailing_commas_is_valid() {
        let text = "{\n  // nota\n  \"a\": [1, 2,], /* x */\n  \"b\": \"//,}\",\n}\n";
        assert!(check("a.json", text).is_empty());
    }

    #[test]
    fn broken_json_reports_its_line() {
        let found = check("a.json", "{\n  \"a\": 1\n  \"b\": 2\n}");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, Some(3));
    }

    #[test]
    fn conflict_markers_are_errors() {
        let found = check("a.rs", "x\n<<<<<<< HEAD\ny\n");
        assert_eq!(found[0].line, Some(2));
    }
}
