//! Steering al estilo de Kiro: Markdown con una cabecera opcional que dice cuándo se entrega al agente.
//! `always` va entero; `fileMatch` va entero si hay cambios en archivos que coinciden y si no solo se
//! lista; `manual` y `auto` se listan con su ruta.

use std::path::{Path, PathBuf};

use crate::functions::storage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inclusion {
    Always,
    FileMatch,
    Manual,
    Auto,
}

impl Inclusion {
    pub fn label(self) -> &'static str {
        match self {
            Inclusion::Always => "Siempre",
            Inclusion::FileMatch => "Por archivos",
            Inclusion::Manual => "Manual",
            Inclusion::Auto => "Automático",
        }
    }
}

#[derive(Clone)]
pub struct Steering {
    pub file: PathBuf,
    /// Nombre del archivo.
    pub base: String,
    pub name: String,
    pub inclusion: Inclusion,
    pub patterns: Vec<String>,
    pub description: String,
    pub body: String,
    /// De todos los proyectos (en la configuración de Tutti), no del repositorio.
    pub global: bool,
}

/// El contexto del proyecto: vive en `steering/` pero se cuenta aparte.
pub const CONTEXT_FILE: &str = "contexto.md";
/// Tope por defecto de lo que se entrega completo (≈3.000 tokens).
const MAX_FULL_CHARS: usize = 12_000;

fn unquote(v: &str) -> &str {
    let v = v.trim();
    ['"', '\'']
        .iter()
        .find_map(|&q| v.strip_prefix(q)?.strip_suffix(q))
        .unwrap_or(v)
}

/// Separa la cabecera (`---` … `---`) del cuerpo.
fn front_matter(raw: &str) -> (&str, &str) {
    let Some(rest) = raw
        .strip_prefix("---")
        .and_then(|r| r.strip_prefix('\n').or_else(|| r.strip_prefix("\r\n")))
    else {
        return ("", raw);
    };
    match rest.find("\n---") {
        Some(end) => {
            let after = &rest[end + 4..];
            (
                &rest[..end],
                after.trim_start_matches('\r').trim_start_matches('\n'),
            )
        }
        None => ("", raw),
    }
}

pub fn parse(file: &Path, raw: &str, global: bool) -> Steering {
    let base = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (head, body) = front_matter(raw);
    let field = |key: &str| {
        head.lines()
            .filter_map(|l| l.trim().split_once(':'))
            .rfind(|(k, _)| *k == key)
            .map(|(_, v)| v.trim().to_owned())
            .unwrap_or_default()
    };
    let inclusion = match unquote(&field("inclusion")) {
        "fileMatch" => Inclusion::FileMatch,
        "manual" => Inclusion::Manual,
        "auto" => Inclusion::Auto,
        // Sin cabecera, siempre (como Kiro).
        _ => Inclusion::Always,
    };
    let pattern = field("fileMatchPattern");
    let patterns = if pattern.starts_with('[') {
        serde_json::from_str::<Vec<String>>(&pattern.replace('\'', "\"")).unwrap_or_default()
    } else if pattern.is_empty() {
        Vec::new()
    } else {
        vec![unquote(&pattern).to_owned()]
    };
    let name = unquote(&field("name")).to_owned();
    let stem = base
        .strip_suffix(".md")
        .or_else(|| base.strip_suffix(".MD"))
        .unwrap_or(&base);
    Steering {
        file: file.to_path_buf(),
        name: if name.is_empty() {
            stem.to_owned()
        } else {
            name
        },
        description: unquote(&field("description")).to_owned(),
        body: body.trim().to_owned(),
        base,
        inclusion,
        patterns,
        global,
    }
}

/// La carpeta de los steering globales, fuera de cualquier repositorio.
pub fn global_dir() -> Option<PathBuf> {
    storage::config_dir().map(|d| d.join("steering"))
}

fn read_dir(dir: &Path, global: bool) -> Vec<Steering> {
    super::list(dir)
        .into_iter()
        .filter(|(name, _, is_dir)| !is_dir && name.to_lowercase().ends_with(".md"))
        .filter_map(|(_, path, _)| {
            let raw = std::fs::read_to_string(&path).ok()?;
            Some(parse(&path, &raw, global))
        })
        .collect()
}

/// Los del proyecto y los globales; si se llaman igual, manda el del proyecto.
pub fn load(root: &Path, global: Option<&Path>) -> Vec<Steering> {
    let mut out = read_dir(&root.join("steering"), false);
    if let Some(global) = global {
        let names: Vec<String> = out.iter().map(|s| s.base.clone()).collect();
        out.extend(
            read_dir(global, true)
                .into_iter()
                .filter(|s| !names.contains(&s.base)),
        );
    }
    out
}

/// ¿El patrón (`*`, `**`, `?`) cubre la ruta? Sin «/», vale el nombre en cualquier carpeta.
pub fn glob_matches(pattern: &str, path: &str) -> bool {
    let dir = pattern.ends_with('/');
    let p = pattern.strip_prefix("./").unwrap_or(pattern);
    let p = p.strip_suffix('/').unwrap_or(p);
    let anchored = p.contains('/');
    let p = p.strip_prefix('/').unwrap_or(p);
    // Un nombre sin comodines también cubre lo que haya dentro de esa carpeta.
    let inside = dir || !p.contains(['*', '?']);
    let starts = std::iter::once(0).chain(path.match_indices('/').map(|(i, _)| i + 1));
    starts
        .take(if anchored { 1 } else { usize::MAX })
        .any(|at| glob_here(p.as_bytes(), &path.as_bytes()[at..], inside))
}

fn glob_here(p: &[u8], s: &[u8], inside: bool) -> bool {
    match p {
        [] => s.is_empty() || (inside && s[0] == b'/'),
        // `**` al final: todo lo que haya dentro.
        [b'*', b'*'] => true,
        // `**/` es «ninguna o varias carpetas».
        [b'*', b'*', rest @ ..] => {
            let rest = rest.strip_prefix(b"/").unwrap_or(rest);
            std::iter::once(0)
                .chain((0..s.len()).filter(|&i| s[i] == b'/').map(|i| i + 1))
                .any(|at| glob_here(rest, &s[at..], inside))
        }
        [b'*', rest @ ..] => (0..=s.len())
            .take_while(|&i| i == 0 || s[i - 1] != b'/')
            .any(|i| glob_here(rest, &s[i..], inside)),
        [b'?', rest @ ..] => {
            s.first().is_some_and(|&c| c != b'/') && glob_here(rest, &s[1..], inside)
        }
        [c, rest @ ..] => s.first() == Some(c) && glob_here(rest, &s[1..], inside),
    }
}

/// Lo que se entrega de un steering: entero o solo su línea en la lista de guías.
pub struct Part {
    pub steering: Steering,
    pub full: bool,
    pub chars: usize,
}

/// El tope de lo que va completo: el ajuste guarda tokens (≈4 caracteres cada uno).
pub fn budget() -> usize {
    storage::setting("steering_max_tokens")
        .and_then(|v| v.as_f64())
        .filter(|&t| t >= 500.0)
        .map_or(MAX_FULL_CHARS, |t| (t * 4.0).round() as usize)
}

/// Qué parte de cada archivo se entrega. `changed`: archivos con cambios, relativos al proyecto.
pub fn assemble(
    project: &Path,
    docs: Vec<Steering>,
    changed: &[String],
    max_chars: usize,
) -> Vec<Part> {
    let mut used = 0;
    // Los «siempre» van antes: si falta sitio, se quedan fuera los demás.
    let (first, rest): (Vec<_>, Vec<_>) = docs
        .into_iter()
        .partition(|d| d.inclusion == Inclusion::Always);
    first
        .into_iter()
        .chain(rest)
        .filter_map(|doc| {
            let matching = doc.inclusion == Inclusion::FileMatch
                && doc
                    .patterns
                    .iter()
                    .any(|p| changed.iter().any(|f| glob_matches(p.trim(), f)));
            if doc.inclusion == Inclusion::Always || matching {
                let size = doc.body.chars().count();
                if size == 0 {
                    return None;
                }
                if used + size <= max_chars {
                    used += size;
                    return Some(Part {
                        steering: doc,
                        full: true,
                        chars: size,
                    });
                }
            }
            let place = if doc.global {
                doc.file.as_path()
            } else {
                doc.file.strip_prefix(project).unwrap_or(&doc.file)
            };
            let chars = format!("- {}: {} ({})", doc.name, doc.description, place.display())
                .chars()
                .count();
            Some(Part {
                steering: doc,
                full: false,
                chars,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_says_when_it_is_delivered() {
        let s = parse(
            Path::new("api.md"),
            "---\ninclusion: fileMatch\nfileMatchPattern: ['src/**/*.rs', \"*.toml\"]\n---\n\n# API\n",
            false,
        );
        assert_eq!(s.inclusion, Inclusion::FileMatch);
        assert_eq!(s.patterns, ["src/**/*.rs", "*.toml"]);
        assert_eq!((s.name.as_str(), s.body.as_str()), ("api", "# API"));
        assert_eq!(
            parse(Path::new("a.md"), "texto", false).inclusion,
            Inclusion::Always
        );
    }

    #[test]
    fn globs_like_the_original() {
        assert!(glob_matches("src/**/*.rs", "src/a.rs"));
        assert!(glob_matches("src/**/*.rs", "src/b/c/a.rs"));
        assert!(!glob_matches("src/**/*.rs", "lib/a.rs"));
        assert!(glob_matches("*.toml", "x/y/Cargo.toml"));
        assert!(!glob_matches("src/*.rs", "src/b/a.rs"));
        assert!(glob_matches("docs", "docs/a.md"));
        assert!(glob_matches("**/*.ts", "a.ts"));
        assert!(!glob_matches("*.ts", "a.tsx"));
    }
}
