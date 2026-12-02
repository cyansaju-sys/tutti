//! Lo que Tutti lee y escribe en la carpeta `.tutti` del proyecto: sin dibujar nada.

pub mod forms;

use std::path::{Path, PathBuf};

/// Carpeta de Tutti en un proyecto, como en la app anterior: `.tutti`, salvo que no exista y `.agents` sí.
pub fn tutti_dir(project: &Path) -> PathBuf {
    let tutti = project.join(".tutti");
    let agents = project.join(".agents");
    if !tutti.exists() && agents.exists() {
        agents
    } else {
        tutti
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Docs,
    Roadmap,
    Specs,
    Hooks,
    Steering,
    Skills,
    Agents,
}

impl Section {
    pub const ALL: [Section; 7] = [
        Section::Docs,
        Section::Roadmap,
        Section::Specs,
        Section::Hooks,
        Section::Steering,
        Section::Skills,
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
            Section::Roadmap | Section::Agents => "",
        }
    }
}

#[derive(Clone)]
pub struct Row {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    /// Etiqueta pequeña a la derecha (evento de un hook, avance de una spec…).
    pub badge: Option<String>,
    /// Texto de error (hook mal formado).
    pub error: bool,
    /// Lo que se abre al pulsarla (la skill abre su SKILL.md; la spec, su requirements.md).
    pub target: PathBuf,
    pub children: Vec<Row>,
}

#[derive(Default)]
pub struct Data {
    pub docs: Vec<Row>,
    pub roadmap: Option<PathBuf>,
    pub specs: Vec<Row>,
    pub hooks: Vec<Row>,
    pub steering: Vec<Row>,
    pub skills: Vec<Row>,
    pub agents_md: Option<(PathBuf, bool)>, // archivo y si apunta a la carpeta de Tutti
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

pub fn plain(name: String, path: PathBuf, is_dir: bool) -> Row {
    Row {
        name,
        target: path.clone(),
        path,
        is_dir,
        badge: None,
        error: false,
        children: Vec::new(),
    }
}

/// Nombre de categoría de la documentación (carpetas de `docs/`).
pub fn category(name: &str) -> String {
    match name {
        "tutorials" => "Tutoriales",
        "how-to" => "Guías prácticas",
        "reference" => "Referencia",
        "explanation" => "Explicación",
        other => other,
    }
    .to_owned()
}

pub fn slug(name: &str) -> String {
    let s: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    s.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Hechas y total de las casillas `- [ ]` / `- [x]` de un tasks.md.
pub fn task_progress(path: &Path) -> Option<(usize, usize)> {
    let text = std::fs::read_to_string(path).ok()?;
    let total = text
        .lines()
        .filter(|l| {
            let l = l.trim_start();
            l.starts_with("- [ ]") || l.starts_with("- [x]") || l.starts_with("- [X]")
        })
        .count();
    let done = text
        .lines()
        .filter(|l| l.trim_start().starts_with("- [x]") || l.trim_start().starts_with("- [X]"))
        .count();
    (total > 0).then_some((done, total))
}

pub fn read_data(project: &Path, root: &Path) -> Data {
    let mut d = Data::default();
    // Documentación: las categorías con documentos y los documentos sueltos.
    for (name, path, is_dir) in list(&root.join("docs")) {
        if is_dir {
            let files: Vec<Row> = list(&path)
                .into_iter()
                .map(|(n, p, dir)| plain(n, p, dir))
                .collect();
            if !files.is_empty() {
                let mut row = plain(category(&name), path, true);
                row.children = files;
                d.docs.push(row);
            }
        } else {
            d.docs.push(plain(name, path, false));
        }
    }
    // Roadmap: el de la carpeta de Tutti y, si no, el que ya tenga el proyecto en la raíz.
    d.roadmap = [
        root.join("roadmap.md"),
        project.join("ROADMAP.md"),
        project.join("roadmap.md"),
    ]
    .into_iter()
    .find(|p| p.is_file());
    // Specs: una carpeta por cambio, con su avance.
    for (name, path, is_dir) in list(&root.join("specs")) {
        if !is_dir {
            continue;
        }
        let mut row = plain(name, path.clone(), true);
        row.badge = task_progress(&path.join("tasks.md")).map(|(a, b)| format!("{a}/{b}"));
        let main = ["requirements.md", "design.md", "tasks.md"]
            .iter()
            .map(|f| path.join(f))
            .find(|p| p.is_file());
        if let Some(main) = main {
            row.target = main;
        }
        d.specs.push(row);
    }
    // Hooks: cada hook de cada archivo .json, con su evento.
    for (name, path, is_dir) in list(&root.join("hooks")) {
        if is_dir || !name.to_lowercase().ends_with(".json") {
            continue;
        }
        let parsed: Option<serde_json::Value> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
        match parsed.as_ref().and_then(|v| v["hooks"].as_array()) {
            Some(hooks) if parsed.as_ref().is_some_and(|v| v["version"] == "v1") => {
                for (i, h) in hooks.iter().enumerate() {
                    let hook_name = h["name"]
                        .as_str()
                        .filter(|n| !n.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("#{}", i + 1));
                    let mut row = plain(hook_name, path.clone(), false);
                    row.badge = h["trigger"].as_str().map(str::to_owned);
                    d.hooks.push(row);
                }
            }
            _ => {
                let mut row = plain(name, path, false);
                row.error = true;
                d.hooks.push(row);
            }
        }
    }
    for (name, path, is_dir) in list(&root.join("steering")) {
        if !is_dir && name.to_lowercase().ends_with(".md") {
            d.steering.push(plain(name, path, false));
        }
    }
    for (name, path, is_dir) in list(&root.join("skills")) {
        let mut row = plain(name, path.clone(), is_dir);
        if is_dir {
            if let Some((_, skill, _)) = list(&path)
                .into_iter()
                .find(|(n, _, _)| n.eq_ignore_ascii_case("skill.md"))
            {
                row.target = skill;
            }
        }
        d.skills.push(row);
    }
    let agents = project.join("AGENTS.md");
    if agents.is_file() {
        let points = std::fs::read_to_string(&agents)
            .map(|t| t.contains(".tutti") || t.contains(".agents"))
            .unwrap_or(false);
        d.agents_md = Some((agents, points));
    }
    d
}

/// Crea lo nuevo de una sección y devuelve el archivo que se abre.
pub fn create_item(root: &Path, s: Section, raw: &str) -> Result<PathBuf, String> {
    let dir = root.join(s.folder());
    let io = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(&dir).map_err(io)?;
    let with_ext = |ext: &str| {
        if Path::new(raw).extension().is_some() {
            raw.to_owned()
        } else {
            format!("{raw}.{ext}")
        }
    };
    let new_file = |path: PathBuf, content: &str| -> Result<PathBuf, String> {
        if path.exists() {
            return Err("Ya existe".to_owned());
        }
        std::fs::write(&path, content).map_err(io)?;
        Ok(path)
    };
    match s {
        Section::Docs => new_file(dir.join(with_ext("md")), ""),
        Section::Specs => {
            let spec = dir.join(slug(raw));
            if spec.exists() {
                return Err("Ya existe".to_owned());
            }
            std::fs::create_dir_all(&spec).map_err(io)?;
            for f in ["design.md", "tasks.md"] {
                std::fs::write(spec.join(f), "").map_err(io)?;
            }
            new_file(spec.join("requirements.md"), "")
        }
        // Hooks, steering y skills se crean con un formulario (`forms`).
        Section::Hooks
        | Section::Steering
        | Section::Skills
        | Section::Roadmap
        | Section::Agents => Err(String::new()),
    }
}
