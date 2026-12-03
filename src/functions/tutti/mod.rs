//! Lo que Tutti lee y escribe en la carpeta `.tutti` del proyecto: sin dibujar nada.

pub mod agents_md;
pub mod forms;
pub mod hooks;
pub mod roadmap;
pub mod steering;

use std::path::{Path, PathBuf};

/// Carpeta de Tutti en un proyecto, como en la app anterior: `.tutti`, salvo que no exista y `.agents` sí.
pub fn tutti_dir(project: &Path) -> PathBuf {
    project.join(dir_name(project))
}

/// El nombre de esa carpeta en este proyecto.
pub fn dir_name(project: &Path) -> &'static str {
    if !project.join(".tutti").exists() && project.join(".agents").exists() {
        ".agents"
    } else {
        ".tutti"
    }
}

const README: &str = "# Tutti\n\nEsta carpeta la crea Tutti en cada proyecto y reúne lo que los agentes necesitan saber. Se versiona con git: así todo el equipo comparte lo mismo. Las subcarpetas solo aparecen cuando añades algo desde la pestaña Tutti.\n\n- `specs/`: las especificaciones, una carpeta por spec con `requirements.md` (qué debe hacer), `design.md` (cómo) y `tasks.md` (las tareas, como casillas).\n- `docs/`: documentación por categorías (Diátaxis): `tutorials`, `how-to`, `reference` y `explanation`.\n- `steering/`: guías para los agentes. `contexto.md` es el contexto del proyecto. Una cabecera `inclusion: always | fileMatch | manual | auto` dice cuándo se entrega cada una.\n- `hooks/`: un `.json` por hook, en el formato de Kiro. No se ejecutan hasta que los permites en el proyecto.\n- `skills/`: habilidades reutilizables (una carpeta por skill, con su `SKILL.md`).\n- `settings.json`: los permisos del proyecto.\n";

/// Crea la carpeta de Tutti (con su README) y, si se pide, una subcarpeta suya. No toca lo que ya exista.
pub fn ensure_dir(project: &Path, sub: &str) -> Result<PathBuf, String> {
    let dir = tutti_dir(project);
    let target = if sub.is_empty() {
        dir.clone()
    } else {
        dir.join(sub)
    };
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let readme = dir.join("README.md");
    if dir_name(project) == ".tutti" && !readme.exists() {
        std::fs::write(readme, README).map_err(|e| e.to_string())?;
    }
    Ok(target)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Docs,
    Roadmap,
    Specs,
    Hooks,
    Steering,
    Skills,
    Mcp,
    Agents,
}

impl Section {
    pub const ALL: [Section; 8] = [
        Section::Docs,
        Section::Roadmap,
        Section::Specs,
        Section::Hooks,
        Section::Steering,
        Section::Skills,
        Section::Mcp,
        Section::Agents,
    ];

    /// Identificador con el que se recuerda la sección abierta (los mismos que en la app anterior).
    pub fn id(self) -> &'static str {
        match self {
            Section::Docs => "docs",
            Section::Roadmap => "roadmap",
            Section::Specs => "specs",
            Section::Hooks => "hooks",
            Section::Steering => "steering",
            Section::Skills => "skills",
            Section::Mcp => "mcp",
            Section::Agents => "agentsmd",
        }
    }

    /// Subcarpeta de la carpeta de Tutti.
    pub fn folder(self) -> &'static str {
        match self {
            Section::Docs => "docs",
            Section::Specs => "specs",
            Section::Hooks => "hooks",
            Section::Steering => "steering",
            Section::Skills => "skills",
            Section::Roadmap | Section::Mcp | Section::Agents => "",
        }
    }
}

/// Una entrada de la documentación o de las skills.
#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// Una carpeta de `docs/` con sus documentos, o un documento suelto (sin hijos).
pub struct Doc {
    pub entry: Entry,
    pub children: Vec<Entry>,
}

pub struct Spec {
    pub name: String,
    pub done: usize,
    pub total: usize,
    /// Los de sus tres archivos que existen.
    pub files: Vec<Entry>,
}

#[derive(Default)]
pub struct Data {
    pub docs: Vec<Doc>,
    pub specs: Vec<Spec>,
    pub hooks: Vec<hooks::Hook>,
    pub trusted: bool,
    pub steering: Vec<(Entry, Option<steering::Steering>)>,
    pub skills: Vec<Entry>,
}

impl Data {
    /// Documentos que hay, contando los de cada categoría.
    pub fn doc_count(&self) -> usize {
        self.docs
            .iter()
            .map(|d| if d.entry.is_dir { d.children.len() } else { 1 })
            .sum()
    }
}

pub fn list(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    let mut out: Vec<(String, PathBuf, bool)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    let path = e.path();
                    let is_dir = std::fs::metadata(&path)
                        .map(|m| m.is_dir())
                        .unwrap_or(false);
                    (e.file_name().to_string_lossy().into_owned(), path, is_dir)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    out
}

fn entries(dir: &Path) -> Vec<Entry> {
    list(dir)
        .into_iter()
        .map(|(name, path, is_dir)| Entry { name, path, is_dir })
        .collect()
}

/// Categorías de la documentación (Diátaxis).
pub const DOC_CATEGORIES: [&str; 4] = ["tutorials", "how-to", "reference", "explanation"];

/// Nombre de una categoría de la documentación (las carpetas de `docs/`).
pub fn category(name: &str) -> &str {
    match name {
        "tutorials" => "Tutoriales",
        "how-to" => "Guías prácticas",
        "reference" => "Referencia",
        "explanation" => "Explicación",
        other => other,
    }
}

pub fn slug(name: &str) -> String {
    let s: String = name
        .trim()
        .to_lowercase()
        .chars()
        // Sin tildes, como el original.
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect();
    s.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Hechas y total de las casillas `- [ ]` / `- [x]` de un tasks.md (también anidadas).
pub fn task_progress(path: &Path) -> Option<(usize, usize)> {
    let text = std::fs::read_to_string(path).ok()?;
    let (mut done, mut total) = (0, 0);
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix(['-', '*']) else {
            continue;
        };
        let mark = rest.trim_start();
        let checked = mark.starts_with("[x]") || mark.starts_with("[X]");
        if rest.starts_with(char::is_whitespace) && (checked || mark.starts_with("[ ]")) {
            total += 1;
            done += usize::from(checked);
        }
    }
    (total > 0).then_some((done, total))
}

pub fn read_data(project: &Path) -> Data {
    let root = tutti_dir(project);
    // Documentación: solo las categorías que ya tienen documentos.
    let docs = entries(&root.join("docs"))
        .into_iter()
        .filter_map(|entry| {
            let children = if entry.is_dir {
                entries(&entry.path)
            } else {
                Vec::new()
            };
            (!entry.is_dir || !children.is_empty()).then_some(Doc { entry, children })
        })
        .collect();
    let mut specs: Vec<Spec> = entries(&root.join("specs"))
        .into_iter()
        .filter(|e| e.is_dir)
        .map(|e| {
            let (done, total) = task_progress(&e.path.join("tasks.md")).unwrap_or_default();
            let files = ["requirements.md", "design.md", "tasks.md"]
                .into_iter()
                .map(|name| Entry {
                    name: name.to_owned(),
                    path: e.path.join(name),
                    is_dir: false,
                })
                .filter(|f| f.path.is_file())
                .collect();
            Spec {
                name: e.name,
                done,
                total,
                files,
            }
        })
        .collect();
    specs.sort_by(|a, b| a.name.cmp(&b.name));
    let mut guides: Vec<(Entry, Option<steering::Steering>)> = entries(&root.join("steering"))
        .into_iter()
        .map(|e| {
            let info = (!e.is_dir && e.name.to_lowercase().ends_with(".md"))
                .then(|| std::fs::read_to_string(&e.path).ok())
                .flatten()
                .map(|raw| steering::parse(&e.path, &raw, false));
            (e, info)
        })
        .collect();
    // Los globales se ven al final, salvo que el proyecto tenga uno con el mismo nombre.
    if let Some(global) = steering::global_dir() {
        let names: Vec<String> = guides.iter().map(|(e, _)| e.name.clone()).collect();
        for e in entries(&global) {
            if e.is_dir || !e.name.to_lowercase().ends_with(".md") || names.contains(&e.name) {
                continue;
            }
            if let Ok(raw) = std::fs::read_to_string(&e.path) {
                let info = steering::parse(&e.path, &raw, true);
                guides.push((e, Some(info)));
            }
        }
    }
    Data {
        docs,
        specs,
        hooks: hooks::load(&root.join("hooks")),
        trusted: hooks::is_trusted(project),
        steering: guides,
        skills: entries(&root.join("skills")),
    }
}

/// Crea un documento en su categoría y devuelve el archivo (sin extensión, `.md`).
pub fn create_doc(project: &Path, category: &str, name: &str) -> Result<PathBuf, String> {
    if name.contains(['/', '\\']) || name.starts_with('.') {
        return Err("Nombre no válido".to_owned());
    }
    let dir = ensure_dir(project, &format!("docs/{category}"))?;
    let has_ext = Path::new(name).extension().is_some();
    let file = dir.join(if has_ext {
        name.to_owned()
    } else {
        format!("{name}.md")
    });
    new_file(&file, "")?;
    Ok(file)
}

fn new_file(file: &Path, content: &str) -> Result<(), String> {
    if file.exists() {
        return Err("Ya existe".to_owned());
    }
    std::fs::write(file, content).map_err(|e| e.to_string())
}

/// Una spec vacía (carpeta con sus tres archivos), sin agente; devuelve requirements.md.
pub fn create_spec(project: &Path, description: &str) -> Result<PathBuf, String> {
    let words: Vec<&str> = description.split_whitespace().take(6).collect();
    let name = slug(&words.join(" "));
    let name = name[..name.len().min(48)].trim_end_matches('-');
    if name.is_empty() {
        return Err("Escribe qué quieres".to_owned());
    }
    let spec = ensure_dir(project, "specs")?.join(name);
    if spec.exists() {
        return Err("Ya existe".to_owned());
    }
    std::fs::create_dir_all(&spec).map_err(|e| e.to_string())?;
    for file in ["design.md", "tasks.md", "requirements.md"] {
        new_file(&spec.join(file), "")?;
    }
    Ok(spec.join("requirements.md"))
}
