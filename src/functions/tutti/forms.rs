//! Formularios guiados para crear hooks, steering y skills (como en la app anterior): los campos, qué falta
//! para poder crear y el archivo que se escribe. No dibuja nada.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{Section, slug, steering};

pub enum Input {
    Text(&'static str),
    Long(&'static str),
    /// Pocas opciones a la vista, para elegir una (botones).
    Choice(&'static [(&'static str, &'static str)]),
    /// Lista desplegable: valor, nombre y una explicación al lado.
    Select(&'static [(&'static str, &'static str, &'static str)]),
}

pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub input: Input,
    pub hint: &'static str,
}

const fn field(key: &'static str, label: &'static str, input: Input, hint: &'static str) -> Field {
    Field {
        key,
        label,
        input,
        hint,
    }
}

const HOOK: &[Field] = &[
    field("name", "Nombre", Input::Text("Revisar al guardar"), ""),
    field("description", "Descripción (opcional)", Input::Text(""), ""),
    field(
        "trigger",
        "Cuándo se ejecuta",
        Input::Select(&[
            ("PostFileSave", "PostFileSave", "al guardarse un archivo"),
            ("PreToolUse", "PreToolUse", "antes de usar una herramienta"),
            (
                "PostToolUse",
                "PostToolUse",
                "después de usar una herramienta",
            ),
            ("Stop", "Stop", "al terminar el agente"),
        ]),
        "",
    ),
    field(
        "matcher",
        "Filtro (expresión regular, opcional)",
        Input::Text("\\.(ts|tsx)$"),
        "Sobre la ruta del archivo. Vacío: todos.",
    ),
    field(
        "action",
        "Qué hace",
        Input::Choice(&[
            ("agent", "Pedírselo al agente"),
            ("command", "Ejecutar un comando"),
        ]),
        "",
    ),
    field(
        "prompt",
        "Qué le pides al agente",
        Input::Long("Revisa el archivo que se acaba de guardar y avísame si hay algo roto."),
        "",
    ),
    field(
        "command",
        "Comando",
        Input::Text("npx eslint --fix $TUTTI_HOOK_FILE"),
        "Se ejecuta en la raíz del proyecto. $TUTTI_HOOK_FILE es el archivo.",
    ),
    field("timeout", "Tiempo máximo (segundos)", Input::Text("60"), ""),
];

const STEERING: &[Field] = &[
    field("name", "Nombre", Input::Text("Estándares de la API"), ""),
    field(
        "scope",
        "¿Dónde vale?",
        Input::Choice(&[
            ("project", "Este proyecto"),
            ("global", "Todos mis proyectos"),
        ]),
        "",
    ),
    field(
        "inclusion",
        "¿Cuándo se entrega?",
        Input::Select(&[
            ("always", "Siempre", "se entrega entero en cada sesión"),
            (
                "fileMatch",
                "Por archivos",
                "entero cuando cambian archivos que coinciden",
            ),
            (
                "manual",
                "Manual",
                "se lista con su ruta; se lee si lo mencionas",
            ),
            (
                "auto",
                "Automático",
                "se lista con su descripción; se lee si viene al caso",
            ),
        ]),
        "",
    ),
    field(
        "patterns",
        "Patrones de archivos",
        Input::Text("src/**/*.rs, **/*.toml"),
        "Separados por comas.",
    ),
    field(
        "description",
        "Descripción",
        Input::Text("Cuándo debe leerlo el agente"),
        "",
    ),
];

const SKILL: &[Field] = &[
    field("name", "Nombre", Input::Text("Revisar pull requests"), ""),
    field(
        "description",
        "Cuándo usarla",
        Input::Text("Qué hace y cuándo usarla"),
        "El agente elige la skill por esta descripción.",
    ),
    field(
        "instructions",
        "Instrucciones (opcional)",
        Input::Long(""),
        "",
    ),
];

/// ¿Esta sección se crea con un formulario? (el resto pide solo un nombre)
pub fn has_form(s: Section) -> bool {
    matches!(s, Section::Hooks | Section::Steering | Section::Skills)
}

/// Título y explicación del formulario; `dir` es el nombre de la carpeta de Tutti (`.tutti` o `.agents`).
pub fn heading(s: Section, dir: &str) -> (&'static str, String) {
    match s {
        Section::Hooks => (
            "Crear un hook",
            format!(
                "Elige cuándo se ejecuta y qué hace. Se guarda como un archivo JSON en {dir}/hooks."
            ),
        ),
        Section::Steering => (
            "Crear un steering",
            format!(
                "Guías en Markdown que los agentes reciben en cada sesión, para no repetir tus convenciones. Se guardan en {dir}/steering."
            ),
        ),
        _ => (
            "Crear una skill",
            format!(
                "Instrucciones que el agente elige según su descripción. Se guardan en {dir}/skills."
            ),
        ),
    }
}

/// Nota antes de los botones, si el formulario la lleva.
pub fn note(s: Section) -> Option<&'static str> {
    match s {
        Section::Hooks => {
            Some("El hook no se ejecuta hasta que permitas los hooks en este proyecto.")
        }
        Section::Steering => Some(
            "Dentro del texto puedes enlazar archivos reales con #[[file:ruta]], #[[file:ruta:12-28]] o #[[folder:ruta]]: se sustituyen por su contenido al entregarlo.",
        ),
        _ => None,
    }
}

/// La explicación de un campo que cambia con lo elegido.
pub fn choice_hint(key: &str, value: &str) -> Option<&'static str> {
    Some(match (key, value) {
        ("scope", "global") => {
            "Se guarda en la configuración de Tutti, fuera de cualquier repositorio. Si el proyecto tiene un archivo con el mismo nombre, manda el del proyecto."
        }
        ("scope", _) => {
            "Se guarda en .tutti/steering: se versiona con git y lo comparte el equipo."
        }
        ("inclusion", "always") => "Se entrega entero en cada sesión. Es el modo por defecto.",
        ("inclusion", "fileMatch") => {
            "Se entrega entero cuando hay cambios en archivos que coinciden con el patrón; si no, solo se lista con su ruta."
        }
        ("inclusion", "manual") => {
            "No se copia: se lista con su ruta para que el agente la lea cuando la menciones."
        }
        ("inclusion", "auto") => {
            "No se copia: se lista con su descripción para que el agente la lea cuando venga al caso."
        }
        _ => return None,
    })
}

/// Texto del botón que crea.
pub fn submit_label(s: Section) -> &'static str {
    match s {
        Section::Hooks => "Crear hook",
        Section::Steering => "Crear steering",
        _ => "Crear skill",
    }
}

pub struct Form {
    pub section: Section,
    /// El hook que se está editando: su archivo y posición.
    pub editing: Option<(PathBuf, usize)>,
    values: HashMap<&'static str, String>,
    pub error: Option<String>,
    /// Ya se intentó crear: los campos que fallan se marcan.
    pub tried: bool,
    /// El primer campo toma el foco al abrir el formulario.
    pub focus_first: bool,
}

impl Form {
    pub fn new(section: Section) -> Self {
        let mut values = HashMap::new();
        match section {
            Section::Hooks => {
                values.insert("trigger", "PostFileSave".to_owned());
                values.insert("action", "agent".to_owned());
                values.insert("timeout", "60".to_owned());
            }
            Section::Steering => {
                values.insert("inclusion", "always".to_owned());
                values.insert("scope", "project".to_owned());
            }
            _ => {}
        }
        Self {
            section,
            editing: None,
            values,
            error: None,
            tried: false,
            focus_first: true,
        }
    }

    /// El formulario relleno con lo que dice un hook, para editarlo.
    pub fn edit_hook(file: &Path, index: usize) -> Option<Self> {
        let hook = super::hooks::read(file, index)?;
        let mut form = Self::new(Section::Hooks);
        form.editing = Some((file.to_path_buf(), index));
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
        for key in ["name", "description", "matcher"] {
            form.values.insert(key, text(&hook[key]));
        }
        if let Some(trigger) = hook["trigger"].as_str() {
            form.values.insert("trigger", trigger.to_owned());
        }
        let action = &hook["action"];
        let kind = if action["type"] == "command" {
            "command"
        } else {
            "agent"
        };
        form.values.insert("action", kind.to_owned());
        form.values.insert("command", text(&action["command"]));
        form.values.insert("prompt", text(&action["prompt"]));
        if let Some(timeout) = hook["timeout"].as_u64() {
            form.values.insert("timeout", timeout.to_string());
        }
        Some(form)
    }

    pub fn title(&self) -> &'static str {
        match (self.section, &self.editing) {
            (Section::Hooks, Some(_)) => "Editar hook",
            (Section::Hooks, None) => "Nuevo hook",
            (Section::Steering, _) => "Nuevo steering",
            _ => "Nueva skill",
        }
    }

    pub fn heading(&self, dir: &str) -> (&'static str, String) {
        if self.editing.is_some() {
            (
                "Editar un hook",
                "Los cambios se guardan en su archivo JSON; el resto de hooks del archivo y su interruptor no se tocan.".to_owned(),
            )
        } else {
            heading(self.section, dir)
        }
    }

    pub fn submit_label(&self) -> &'static str {
        if self.editing.is_some() {
            "Guardar cambios"
        } else {
            submit_label(self.section)
        }
    }

    pub fn fields(&self) -> &'static [Field] {
        match self.section {
            Section::Hooks => HOOK,
            Section::Steering => STEERING,
            _ => SKILL,
        }
    }

    pub fn get(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }

    pub fn value_mut(&mut self, key: &'static str) -> &mut String {
        self.values.entry(key).or_default()
    }

    /// Los campos que tocan según lo elegido (p. ej. el comando solo si el hook ejecuta un comando).
    pub fn visible(&self, key: &str) -> bool {
        match (self.section, key) {
            (Section::Hooks, "prompt") => self.get("action") == "agent",
            (Section::Hooks, "command" | "timeout") => self.get("action") == "command",
            (Section::Steering, "patterns") => self.get("inclusion") == "fileMatch",
            (Section::Steering, "description") => self.get("inclusion") == "auto",
            _ => true,
        }
    }

    /// Qué falta para poder crear, o `Ok`.
    fn validate(&self) -> Result<(), (&'static str, &'static str)> {
        if self.get("name").trim().is_empty() {
            return Err(("name", "Falta el nombre"));
        }
        match self.section {
            Section::Hooks => {
                let matcher = self.get("matcher").trim();
                if !matcher.is_empty() && fancy_regex::Regex::new(matcher).is_err() {
                    return Err(("matcher", "No es una expresión regular válida"));
                }
                if self.get("action") == "command" {
                    if self.get("command").trim().is_empty() {
                        return Err(("command", "Escribe el comando"));
                    }
                    let t = self.get("timeout").trim();
                    let ok = !t.is_empty()
                        && t.chars().all(|c| c.is_ascii_digit())
                        && t.parse::<u32>().is_ok_and(|n| n <= 3600);
                    if !ok {
                        return Err(("timeout", "El tiempo máximo son segundos, hasta 3600"));
                    }
                } else if self.get("prompt").trim().is_empty() {
                    return Err(("prompt", "Escribe qué le pides al agente"));
                }
            }
            Section::Steering => {
                if self.get("inclusion") == "fileMatch" && patterns(self.get("patterns")).is_empty()
                {
                    return Err(("patterns", "Escribe al menos un patrón"));
                }
                if self.get("inclusion") == "auto" && self.get("description").trim().is_empty() {
                    return Err(("description", "Escribe la descripción"));
                }
            }
            _ => {
                if self.get("description").trim().is_empty() {
                    return Err((
                        "description",
                        "Escribe cuándo usarla: sin descripción el agente no sabría elegirla",
                    ));
                }
            }
        }
        Ok(())
    }

    /// El campo que falla y por qué (se marca al intentar crear).
    pub fn problem(&self) -> Option<(&'static str, &'static str)> {
        self.validate().err()
    }

    /// Valida y escribe el archivo nuevo en la carpeta de Tutti; devuelve el archivo creado.
    pub fn create(&self, root: &Path) -> Result<PathBuf, String> {
        self.validate().map_err(|(_, message)| message.to_owned())?;
        if let Some((file, index)) = &self.editing {
            super::hooks::replace(file, *index, self.hook_fields())
                .ok_or("No se pudo leer el hook: revisa su archivo")?;
            return Ok(file.clone());
        }
        // El steering global vive en la configuración de Tutti, fuera de los repositorios.
        let dir = if self.section == Section::Steering && self.get("scope") == "global" {
            steering::global_dir().ok_or("No hay carpeta de configuración")?
        } else {
            root.join(self.section.folder())
        };
        let io = |e: std::io::Error| e.to_string();
        let name = self.get("name").trim();
        let id = slug(name);
        let id = if id.is_empty() {
            "nuevo".to_owned()
        } else {
            id
        };
        let (file, content) = match self.section {
            Section::Hooks => (dir.join(format!("{id}.json")), self.hook_file()),
            Section::Steering => (dir.join(format!("{id}.md")), self.steering_file()),
            _ => (dir.join(&id).join("SKILL.md"), self.skill_file(&id)),
        };
        if file.exists() {
            return Err("Ya existe".to_owned());
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        std::fs::write(&file, content).map_err(io)?;
        Ok(file)
    }

    /// Los campos de un hook (formato de Kiro): solo los que se rellenaron.
    fn hook_fields(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut hook = serde_json::Map::new();
        hook.insert("name".into(), self.get("name").trim().into());
        let description = self.get("description").trim();
        if !description.is_empty() {
            hook.insert("description".into(), description.into());
        }
        hook.insert("trigger".into(), self.get("trigger").into());
        let matcher = self.get("matcher").trim();
        if !matcher.is_empty() {
            hook.insert("matcher".into(), matcher.into());
        }
        let command = self.get("action") == "command";
        hook.insert(
            "action".into(),
            if command {
                serde_json::json!({ "type": "command", "command": self.get("command").trim() })
            } else {
                serde_json::json!({ "type": "agent", "prompt": self.get("prompt").trim() })
            },
        );
        let timeout: u32 = self.get("timeout").trim().parse().unwrap_or(60);
        if command && timeout != 60 {
            hook.insert("timeout".into(), timeout.into());
        }
        hook
    }

    fn hook_file(&self) -> String {
        let mut hook = self.hook_fields();
        hook.insert("enabled".into(), true.into());
        let root = serde_json::json!({ "version": "v1", "hooks": [hook] });
        serde_json::to_string_pretty(&root).unwrap_or_default() + "\n"
    }

    /// El steering: cabecera con su modo y un título para empezar a escribir.
    fn steering_file(&self) -> String {
        let name = self.get("name").trim().trim_end_matches(".md").to_owned();
        let inclusion = self.get("inclusion");
        let mut head = vec![format!("inclusion: {inclusion}")];
        if inclusion == "fileMatch" {
            let list = patterns(self.get("patterns"));
            let value = if list.len() == 1 {
                serde_json::json!(list[0])
            } else {
                serde_json::json!(list)
            };
            head.push(format!("fileMatchPattern: {value}"));
        }
        if inclusion == "auto" {
            head.push(format!(
                "name: {}",
                name.split_whitespace()
                    .collect::<Vec<_>>()
                    .join("-")
                    .to_lowercase()
            ));
            head.push(format!(
                "description: {}",
                self.get("description").trim().replace('\n', " ")
            ));
        }
        format!("---\n{}\n---\n\n# {name}\n", head.join("\n"))
    }

    /// El SKILL.md: cabecera con nombre y descripción, y las instrucciones escritas o un esqueleto corto.
    fn skill_file(&self, id: &str) -> String {
        let description = self
            .get("description")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let body = self.get("instructions").trim();
        let name = self.get("name").trim();
        let text = if body.is_empty() {
            format!(
                "\n# {name}\n\n## Cuándo usarla\n\n- \n\n## Pasos\n\n1. \n2. \n\n## Notas\n\n- \n"
            )
        } else {
            format!("\n# {name}\n\n{body}\n")
        };
        format!("---\nname: {id}\ndescription: {description}\n---\n{text}")
    }
}

/// Los tres archivos base (producto, tecnología y estructura), que se entregan siempre.
const FOUNDATION: [(&str, &str); 3] = [
    (
        "product.md",
        "# Producto\n\n## Propósito\n\n## Usuarios\n\n## Funciones clave\n\n## Objetivos\n",
    ),
    (
        "tech.md",
        "# Tecnología\n\n## Lenguajes y frameworks\n\n## Librerías y herramientas\n\n## Comandos (ejecutar, probar, compilar)\n\n## Restricciones técnicas\n",
    ),
    (
        "structure.md",
        "# Estructura\n\n## Organización de archivos\n\n## Convenciones de nombres\n\n## Patrones de importación\n\n## Arquitectura\n",
    ),
];

/// Crea los que falten en `steering/` (los que existan no se tocan); devuelve product.md.
pub fn create_foundation(project: &Path) -> Result<PathBuf, String> {
    let dir = super::ensure_dir(project, "steering")?;
    let mut created = false;
    for (name, body) in FOUNDATION {
        let file = dir.join(name);
        if !file.exists() {
            std::fs::write(file, format!("---\ninclusion: always\n---\n\n{body}"))
                .map_err(|e| e.to_string())?;
            created = true;
        }
    }
    if !created {
        return Err("Los archivos base ya existen".to_owned());
    }
    Ok(dir.join("product.md"))
}

/// Los patrones que escribió el usuario, uno por elemento.
fn patterns(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        // Una por prueba: corren a la vez.
        let thread = std::thread::current();
        let name = thread.name().unwrap_or_default().replace(':', "-");
        let dir = std::env::temp_dir().join(format!("tutti-forms-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn hook_needs_name_and_prompt() {
        let mut f = Form::new(Section::Hooks);
        assert!(f.create(&temp()).is_err());
        *f.value_mut("name") = "Revisar".into();
        assert_eq!(
            f.create(&temp()).unwrap_err(),
            "Escribe qué le pides al agente"
        );
    }

    #[test]
    fn hook_file_is_valid_v1() {
        let dir = temp();
        let mut f = Form::new(Section::Hooks);
        *f.value_mut("name") = "Revisar al guardar".into();
        *f.value_mut("action") = "command".into();
        *f.value_mut("command") = "cargo fmt".into();
        let file = f.create(&dir).unwrap();
        assert!(file.ends_with("hooks/revisar-al-guardar.json"));
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(v["version"], "v1");
        assert_eq!(v["hooks"][0]["action"]["command"], "cargo fmt");
        assert_eq!(v["hooks"][0]["enabled"], true);
        assert!(f.create(&dir).is_err()); // ya existe
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn steering_and_skill_files() {
        let dir = temp();
        let mut s = Form::new(Section::Steering);
        *s.value_mut("name") = "API".into();
        *s.value_mut("inclusion") = "fileMatch".into();
        *s.value_mut("patterns") = "src/**/*.rs".into();
        let text = std::fs::read_to_string(s.create(&dir).unwrap()).unwrap();
        assert!(text.contains("inclusion: fileMatch\nfileMatchPattern: \"src/**/*.rs\""));
        let mut k = Form::new(Section::Skills);
        *k.value_mut("name") = "Revisar PRs".into();
        *k.value_mut("description") = "Al revisar PRs".into();
        let file = k.create(&dir).unwrap();
        assert!(file.ends_with("skills/revisar-prs/SKILL.md"));
        assert!(
            std::fs::read_to_string(file)
                .unwrap()
                .starts_with("---\nname: revisar-prs\ndescription: Al revisar PRs\n---")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
