//! Búsqueda y reemplazo de texto, con las reglas de la app anterior: en el proyecto respeta
//! `.gitignore` cuando hay git y salta binarios y archivos enormes. Se busca línea a línea.

use std::path::{Path, PathBuf};

use fancy_regex::{Captures, Regex};

use crate::functions::git;
use crate::i18n::t;

const MAX_FILES: usize = 500;
const MAX_MATCHES: usize = 5000;
const MAX_FILE_BYTES: u64 = 1_000_000;
/// De cada línea con coincidencia solo se guarda un trozo.
const MAX_LINE: usize = 300;
const LEAD: usize = 40;
const SKIP_DIRS: [&str; 12] = [
    ".git",
    "node_modules",
    "out",
    "dist",
    "build",
    "release",
    ".next",
    ".cache",
    "coverage",
    "__pycache__",
    ".venv",
    "target",
];

#[derive(Clone, Default, PartialEq)]
pub struct Options {
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    /// «*.ts, src/**»
    pub include: String,
    pub exclude: String,
}

pub struct Match {
    /// Línea (desde 1), columna y largo en caracteres.
    pub line: usize,
    pub col: usize,
    pub len: usize,
    /// El trozo de línea: antes, lo encontrado y después.
    pub before: String,
    pub found: String,
    pub after: String,
}

pub struct File {
    pub path: PathBuf,
    /// Ruta dentro del proyecto, con «/».
    pub rel: String,
    pub matches: Vec<Match>,
}

#[derive(Default)]
pub struct Results {
    pub files: Vec<File>,
    pub total: usize,
    pub truncated: bool,
}

/// La expresión que busca lo pedido, o el motivo por el que no vale.
pub fn matcher(options: &Options) -> Result<Regex, String> {
    let mut source = if options.regex {
        options.query.clone()
    } else {
        fancy_regex::escape(&options.query).into_owned()
    };
    if options.whole_word {
        source = format!(r"\b(?:{source})\b");
    }
    if !options.case_sensitive {
        source = format!("(?i){source}");
    }
    Regex::new(&source).map_err(|_| t("find.invalid").to_owned())
}

/// Cada línea sin su fin, el fin («\n», «\r\n» o nada) y el byte en el que empieza.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str, &str)> {
    text.split_inclusive('\n').scan(0, |at, whole| {
        let start = *at;
        *at += whole.len();
        let line = whole.strip_suffix('\n').unwrap_or(whole);
        let line = line.strip_suffix('\r').unwrap_or(line);
        Some((start, line, &whole[line.len()..]))
    })
}

/// Las coincidencias de una línea, en bytes. Las vacías (p. ej. con «a*») no cuentan.
fn in_line<'a>(re: &'a Regex, line: &'a str) -> impl Iterator<Item = (usize, usize)> + 'a {
    re.find_iter(line)
        .map_while(Result::ok)
        .map(|m| (m.start(), m.end()))
        .filter(|(from, to)| from < to)
}

/// Las primeras `limit` coincidencias de un texto, en bytes.
pub fn ranges(re: &Regex, text: &str, limit: usize) -> Vec<(usize, usize)> {
    lines(text)
        .flat_map(|(start, line, _)| {
            in_line(re, line).map(move |(from, to)| (start + from, start + to))
        })
        .take(limit)
        .collect()
}

/// Con expresión regular la sustitución admite `$1`, `$&` y `$$`.
fn expand(replacement: &str, found: &Captures) -> String {
    let mut out = String::new();
    let mut chars = replacement.chars().peekable();
    let group = |i: usize| found.get(i).map_or("", |m| m.as_str());
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('$') => {
                out.push('$');
                chars.next();
            }
            Some('&') => {
                out.push_str(group(0));
                chars.next();
            }
            Some(d) if d.is_ascii_digit() => {
                let mut number = 0;
                for _ in 0..2 {
                    let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) else {
                        break;
                    };
                    number = number * 10 + d as usize;
                    chars.next();
                }
                out.push_str(group(number));
            }
            _ => out.push('$'),
        }
    }
    out
}

/// El texto con las coincidencias cambiadas (todas, o solo la que empieza en el byte `only`) y
/// cuántas fueron. Los fines de línea se quedan como estaban.
pub fn replace(
    re: &Regex,
    options: &Options,
    text: &str,
    replacement: &str,
    only: Option<usize>,
) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    for (start, line, ending) in lines(text) {
        let mut done = 0;
        for found in re.captures_iter(line).map_while(Result::ok) {
            let Some(whole) = found.get(0) else {
                continue;
            };
            if whole.start() == whole.end() || only.is_some_and(|at| at != start + whole.start()) {
                continue;
            }
            out.push_str(&line[done..whole.start()]);
            if options.regex {
                out.push_str(&expand(replacement, &found));
            } else {
                out.push_str(replacement);
            }
            done = whole.end();
            count += 1;
        }
        out.push_str(&line[done..]);
        out.push_str(ending);
    }
    (out, count)
}

/// «*.ts, src/**» como expresiones sobre rutas con «/». Sin «/», vale el nombre en cualquier carpeta.
fn globs(list: &str) -> Vec<Regex> {
    list.split(',')
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .filter_map(|glob| {
            let dir = glob.ends_with('/');
            let pattern = glob.strip_prefix("./").unwrap_or(glob);
            let pattern = pattern.strip_suffix('/').unwrap_or(pattern);
            let anchored = pattern.contains('/');
            let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
            let body = fancy_regex::escape(pattern)
                .replace(r"\*\*/", "(?:.*/)?")
                .replace(r"\*\*", "(?:.*/)?")
                .replace(r"\*", "[^/]*")
                .replace(r"\?", "[^/]");
            let prefix = if anchored { "" } else { "(?:.*/)?" };
            let inside = if dir || !pattern.contains(['*', '?']) {
                "(?:/.*)?"
            } else {
                ""
            };
            Regex::new(&format!("^{prefix}{body}{inside}$")).ok()
        })
        .collect()
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if !SKIP_DIRS.iter().any(|d| entry.file_name() == *d) {
                walk(root, &path, out);
            }
        } else if kind.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn names(root: &Path) -> Vec<String> {
    let args = ["ls-files", "-z", "-co", "--exclude-standard"];
    let mut names: Vec<String> = match git::run(root, &args) {
        Ok(out) => out
            .split('\0')
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .collect(),
        Err(_) => {
            let mut out = Vec::new();
            walk(root, root, &mut out);
            out
        }
    };
    names.sort();
    names.dedup();
    names
}

/// El contenido de un archivo de texto que no sea enorme. No sigue enlaces.
fn read(path: &Path) -> Option<String> {
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes.iter().take(8000).any(|&b| b == 0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn matched(number: usize, line: &str, from: usize, to: usize) -> Match {
    let start = line[..from]
        .char_indices()
        .rev()
        .nth(LEAD - 1)
        .map_or(0, |(i, _)| i);
    let lead = if start > 0 { "…" } else { "" };
    Match {
        line: number,
        col: line[..from].chars().count(),
        len: line[from..to].chars().count(),
        before: format!("{lead}{}", line[start..from].trim_start()),
        found: line[from..to].chars().take(MAX_LINE).collect(),
        after: line[to..].chars().take(MAX_LINE).collect(),
    }
}

pub fn search(root: &Path, options: &Options) -> Result<Results, String> {
    let mut results = Results::default();
    if options.query.is_empty() {
        return Ok(results);
    }
    let re = matcher(options)?;
    let include = globs(&options.include);
    let exclude = globs(&options.exclude);
    let any = |list: &[Regex], rel: &str| list.iter().any(|g| g.is_match(rel).unwrap_or(false));
    for rel in names(root) {
        if (!include.is_empty() && !any(&include, &rel)) || any(&exclude, &rel) {
            continue;
        }
        let path = root.join(&rel);
        let Some(text) = read(&path) else {
            continue;
        };
        let mut matches = Vec::new();
        for (i, (_, line, _)) in lines(&text).enumerate() {
            for (from, to) in in_line(&re, line).take(MAX_MATCHES - results.total) {
                matches.push(matched(i + 1, line, from, to));
                results.total += 1;
            }
        }
        if !matches.is_empty() {
            results.files.push(File { path, rel, matches });
        }
        if results.total >= MAX_MATCHES || results.files.len() >= MAX_FILES {
            results.truncated = true;
            break;
        }
    }
    Ok(results)
}

/// Reemplaza en los archivos dados, solo dentro del proyecto. Devuelve (archivos, reemplazos).
pub fn replace_in_files(
    root: &Path,
    options: &Options,
    replacement: &str,
    paths: &[PathBuf],
) -> Result<(usize, usize), String> {
    let re = matcher(options)?;
    let (mut files, mut total) = (0, 0);
    for path in paths {
        let inside = path.strip_prefix(root).is_ok_and(|rel| {
            rel.components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        });
        let Some(text) = inside.then(|| read(path)).flatten() else {
            continue;
        };
        let (new, count) = replace(&re, options, &text, replacement, None);
        // Un archivo que no se puede escribir se salta.
        if count > 0 && std::fs::write(path, new).is_ok() {
            files += 1;
            total += count;
        }
    }
    Ok((files, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tutti-search-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        std::fs::write(
            dir.join("src/a.ts"),
            "const Foo = 1\nlet foobar = Foo + 2\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/b.md"), "sin nada\nfoo\n").unwrap();
        std::fs::write(dir.join("node_modules/x.js"), "foo").unwrap();
        std::fs::write(dir.join("bin.dat"), [102, 111, 111, 0, 1]).unwrap();
        dir
    }

    fn options(query: &str) -> Options {
        Options {
            query: query.into(),
            ..Options::default()
        }
    }

    fn rels(results: &Results) -> Vec<&str> {
        results.files.iter().map(|f| f.rel.as_str()).collect()
    }

    #[test]
    fn finds_by_line_and_column_and_filters() {
        let dir = project("find");
        let found = search(&dir, &options("foo")).unwrap();
        assert_eq!(rels(&found), ["src/a.ts", "src/b.md"]);
        let at: Vec<_> = found.files[0]
            .matches
            .iter()
            .map(|m| (m.line, m.col))
            .collect();
        assert_eq!(at, [(1, 6), (2, 4), (2, 13)]);
        assert_eq!(found.total, 4);

        let total = |o: Options| search(&dir, &o).map(|r| r.total);
        let mut o = options("Foo");
        o.case_sensitive = true;
        assert_eq!(total(o), Ok(2));
        let mut o = options("foo");
        o.whole_word = true;
        assert_eq!(total(o), Ok(3));
        let mut o = options("fo+b");
        o.regex = true;
        assert_eq!(total(o.clone()), Ok(1));
        o.query = "(".into();
        assert!(total(o).is_err());

        let mut o = options("foo");
        o.include = "*.md".into();
        assert_eq!(rels(&search(&dir, &o).unwrap()), ["src/b.md"]);
        o.include.clear();
        o.exclude = "src/".into();
        assert_eq!(total(o), Ok(0));
        assert!(globs("*.ts")[0].is_match("src/x/a.ts").unwrap());
        assert!(!globs("src/*.ts")[0].is_match("src/x/a.ts").unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn replaces_keeping_line_endings_and_stays_inside() {
        let dir = project("replace");
        let file = dir.join("src/a.ts");
        std::fs::write(&file, "foo 1\r\nFoo 2\r\n").unwrap();
        let outside = project("outside").join("src/b.md");
        let done = replace_in_files(
            &dir,
            &options("foo"),
            "$1",
            &[file.clone(), outside.clone()],
        );
        assert_eq!(done, Ok((1, 2)));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "$1 1\r\n$1 2\r\n");
        assert_eq!(std::fs::read_to_string(outside).unwrap(), "sin nada\nfoo\n");

        let mut o = options(r"(\w+) = (\d)");
        o.regex = true;
        let re = matcher(&o).unwrap();
        let (text, count) = replace(&re, &o, "let x = 1\n", "$2 <- $1 [$&] $$", None);
        assert_eq!((text.as_str(), count), ("let 1 <- x [x = 1] $\n", 1));

        let o = options("a");
        let re = matcher(&o).unwrap();
        assert_eq!(ranges(&re, "a\na a", 10), [(0, 1), (2, 3), (4, 5)]);
        assert_eq!(replace(&re, &o, "a\na a", "b", Some(2)).0, "a\nb a");
        let _ = std::fs::remove_dir_all(dir);
    }
}
