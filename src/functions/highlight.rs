//! Colores de sintaxis: definiciones de `two-face` (las de `bat`) con el tema Catppuccin Mocha,
//! a juego con los iconos. Solo se rehacen las líneas que cambian.

use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use syntect::highlighting::{HighlightIterator, HighlightState, Highlighter as Painter, Theme};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};
use two_face::theme::EmbeddedThemeName;

/// Con textos mayores no se colorea: iría a tirones.
const MAX_TEXT: usize = 600 * 1024;
const MAX_LINE: usize = 4000;

/// Un tramo de una línea: cuántos bytes y de qué color.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span {
    pub len: usize,
    pub color: [u8; 3],
}

fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

/// Si se colorea para fondo claro.
static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_light(light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
}

fn light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

fn theme() -> &'static Theme {
    static THEMES: [OnceLock<Theme>; 2] = [OnceLock::new(), OnceLock::new()];
    let light = light();
    THEMES[usize::from(light)].get_or_init(|| {
        two_face::theme::extra()
            .get(if light {
                EmbeddedThemeName::CatppuccinLatte
            } else {
                EmbeddedThemeName::CatppuccinMocha
            })
            .clone()
    })
}

/// La sintaxis de un archivo (por nombre o extensión) o de un bloque de código («rs», «python»).
fn find(name: &str) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    let extension = name.rsplit('.').next().unwrap_or(name);
    // La de JavaScript no entiende JSX y no hay para «jsx», «mjs» ni «cjs»: la de TSX sirve a todos.
    let (name, extension) = match extension {
        "js" | "jsx" | "mjs" | "cjs" | "javascript" => ("tsx", "tsx"),
        "mts" | "cts" => ("ts", "ts"),
        "astro" => ("html", "html"),
        _ => (name, extension),
    };
    set.find_syntax_by_extension(name)
        .or_else(|| set.find_syntax_by_extension(extension))
        .or_else(|| set.find_syntax_by_token(name))
        .filter(|s| s.name != "Plain Text")
}

type State = (ParseState, HighlightState);

struct Line {
    text: String,
    spans: Vec<Span>,
    after: State,
}

pub struct Highlighter {
    syntax: &'static SyntaxReference,
    /// Con qué tema se colorearon las líneas.
    light: bool,
    start: State,
    lines: Vec<Line>,
}

impl Highlighter {
    fn new(syntax: &'static SyntaxReference) -> Self {
        let painter = Painter::new(theme());
        Self {
            syntax,
            light: light(),
            start: (
                ParseState::new(syntax),
                HighlightState::new(&painter, ScopeStack::new()),
            ),
            lines: Vec::new(),
        }
    }

    /// `None` si no se conoce el lenguaje del archivo.
    pub fn for_path(path: &Path) -> Option<Self> {
        find(path.file_name()?.to_str()?).map(Self::new)
    }

    pub fn for_language(token: &str) -> Option<Self> {
        find(token).map(Self::new)
    }

    /// Los tramos de todo el texto, en orden; `None` si es demasiado grande.
    pub fn spans(&mut self, text: &str) -> Option<impl Iterator<Item = &Span>> {
        if text.len() > MAX_TEXT {
            self.lines.clear();
            return None;
        }
        if self.light != light() {
            *self = Self::new(self.syntax);
        }
        self.update(text);
        Some(self.lines.iter().flat_map(|l| &l.spans))
    }

    fn update(&mut self, text: &str) {
        let new: Vec<&str> = text.split_inclusive('\n').collect();
        let old = &mut self.lines;
        let same = old
            .iter()
            .zip(&new)
            .take_while(|(o, n)| o.text == **n)
            .count();
        if same == old.len() && same == new.len() {
            return;
        }
        let tail = old[same..]
            .iter()
            .rev()
            .zip(new[same..].iter().rev())
            .take_while(|(o, n)| o.text == **n)
            .count();

        let mut rest: Vec<Line> = old.split_off(same);
        let painter = Painter::new(theme());
        let mut state = old.last().map_or(&self.start, |l| &l.after).clone();
        for (i, line) in new.iter().enumerate().skip(same) {
            // En la cola sin cambios: si se llega en el mismo estado que antes, el resto vale.
            let left = new.len() - i;
            if left <= tail {
                let j = rest.len() - left;
                if j > 0 && rest[j - 1].after == state {
                    old.extend(rest.drain(j..));
                    return;
                }
            }
            let spans = paint(&painter, &mut state, line);
            old.push(Line {
                text: (*line).to_owned(),
                spans,
                after: state.clone(),
            });
        }
    }
}

fn paint(painter: &Painter, state: &mut State, line: &str) -> Vec<Span> {
    let plain = || {
        let c = theme().settings.foreground;
        vec![Span {
            len: line.len(),
            color: c.map_or([230, 232, 239], |c| [c.r, c.g, c.b]),
        }]
    };
    if line.len() > MAX_LINE {
        return plain();
    }
    let Ok(ops) = state.0.parse_line(line, syntaxes()) else {
        return plain();
    };
    let mut spans: Vec<Span> = Vec::new();
    for (style, text) in HighlightIterator::new(&mut state.1, &ops, line, painter) {
        let c = style.foreground;
        let color = [c.r, c.g, c.b];
        match spans.last_mut() {
            Some(last) if last.color == color => last.len += text.len(),
            _ => spans.push(Span {
                len: text.len(),
                color,
            }),
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(h: &mut Highlighter, text: &str) -> Vec<Span> {
        h.spans(text).unwrap().copied().collect()
    }

    #[test]
    fn knows_common_languages() {
        for name in [
            "a.rs",
            "a.ts",
            "a.tsx",
            "a.js",
            "a.jsx",
            "a.mjs",
            "a.cjs",
            "a.mts",
            "a.astro",
            "a.py",
            "Cargo.toml",
            "a.go",
            "a.json",
            "a.yaml",
            "a.md",
            "Dockerfile",
            "a.sh",
            "a.c",
            "a.java",
            "a.html",
            "a.css",
        ] {
            assert!(Highlighter::for_path(Path::new(name)).is_some(), "{name}");
        }
    }

    #[test]
    fn editing_gives_the_same_result_as_starting_over() {
        let versions = [
            "fn a() {\n    let x = 1;\n}\nfn b() {}\n",
            "fn a() {\n    let x = \"dos\";\n}\nfn b() {}\n",
            "/* abre\nfn a() {\n    let x = 1;\n}\nfn b() {}\n",
            "fn a() {\n    let x = 1;\n}\nfn b() {}\n",
            "fn a() {\n}\nfn b() {}\n",
            "\nfn a() {\n}\nfn b() {}\n\n",
            "",
            "let y = 2;",
        ];
        let mut live = Highlighter::for_language("rs").unwrap();
        for text in versions {
            let mut fresh = Highlighter::for_language("rs").unwrap();
            assert_eq!(all(&mut live, text), all(&mut fresh, text), "{text:?}");
            assert_eq!(
                all(&mut live, text).iter().map(|s| s.len).sum::<usize>(),
                text.len()
            );
        }
    }
}
