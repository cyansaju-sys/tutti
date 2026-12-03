//! Servidores MCP de cada agente: leerlos de sus archivos de configuración, y lo que se muestra de ellos.
//! Se añaden y quitan con el propio comando de cada agente (ver `manage`).

pub mod disabled;
pub mod manage;
pub mod mirror;
pub mod probe;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub type Object = Map<String, Value>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Agent {
    Claude,
    Opencode,
    Gemini,
    Codex,
    Agy,
    Qwen,
    Cursor,
}

impl Agent {
    pub const ALL: [Agent; 7] = [
        Agent::Claude,
        Agent::Opencode,
        Agent::Gemini,
        Agent::Codex,
        Agent::Agy,
        Agent::Qwen,
        Agent::Cursor,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Opencode => "opencode",
            Agent::Gemini => "gemini",
            Agent::Codex => "codex",
            Agent::Agy => "agy",
            Agent::Qwen => "qwen",
            Agent::Cursor => "cursor",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Opencode => "OpenCode",
            Agent::Gemini => "Gemini CLI",
            Agent::Codex => "Codex",
            Agent::Agy => "Antigravity",
            Agent::Qwen => "Qwen Code",
            Agent::Cursor => "Cursor Agent",
        }
    }

    /// El comando con el que se detecta.
    fn command(self) -> &'static str {
        match self {
            Agent::Cursor => "cursor-agent",
            other => other.id(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// Compartido en el repositorio (`.mcp.json`).
    Shared,
    Project,
    Global,
}

impl Scope {
    pub fn id(self) -> &'static str {
        match self {
            Scope::Shared => "shared",
            Scope::Project => "project",
            Scope::Global => "global",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [Scope::Shared, Scope::Project, Scope::Global]
            .into_iter()
            .find(|s| s.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Scope::Global => "Todos los proyectos",
            Scope::Project => "Este proyecto",
            Scope::Shared => "Compartido (.mcp.json)",
        }
    }
}

#[derive(Clone)]
pub struct Server {
    pub name: String,
    pub agent: Agent,
    pub scope: Scope,
    pub remote: bool,
    /// URL o línea de comando.
    pub target: String,
    pub config: Object,
    pub source: PathBuf,
    pub disabled: bool,
}

/// Lo que hace falta para añadir un servidor.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Spec {
    pub name: String,
    pub remote: bool,
    pub url: String,
    pub sse: bool,
    pub command: String,
    pub args: Vec<String>,
    pub headers: BTreeMap<String, String>,
    pub env: BTreeMap<String, String>,
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// El PATH con las carpetas donde suelen instalarse las CLI de los agentes.
pub fn extended_path() -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for extra in [
        ".local/bin",
        ".npm-global/bin",
        ".cargo/bin",
        ".opencode/bin",
        ".bun/bin",
    ] {
        dirs.push(home().join(extra));
    }
    dirs.push("/usr/local/bin".into());
    std::env::join_paths(dirs).unwrap_or_default()
}

pub fn installed(agent: Agent) -> bool {
    std::env::split_paths(&extended_path()).any(|d| d.join(agent.command()).is_file())
}

/// El JSON de un archivo; vacío si no existe o está roto.
pub fn read_json(path: &Path) -> Object {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn object(v: Option<&Value>) -> Object {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

pub fn mcp_servers(path: &Path) -> Object {
    object(read_json(path).get("mcpServers"))
}

/// Escribe de golpe (temporal y renombrado), siguiendo enlaces y conservando los permisos.
pub fn write_atomic(file: &Path, text: &str) -> Result<(), String> {
    let io = |e: std::io::Error| format!("No se pudo editar {}: {e}", file.display());
    let target = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let mut tmp = target.clone().into_os_string();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let permissions = std::fs::metadata(&target).ok().map(|m| m.permissions());
    let written = std::fs::write(&tmp, "")
        .and_then(|()| match permissions {
            Some(p) => std::fs::set_permissions(&tmp, p),
            None => Ok(()),
        })
        .and_then(|()| std::fs::write(&tmp, text))
        .and_then(|()| std::fs::rename(&tmp, &target));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.map_err(io)
}

pub fn write_json(file: &Path, data: &Object) -> Result<(), String> {
    let text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    write_atomic(file, &(text + "\n"))
}

pub fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn strings(v: Option<&Value>) -> BTreeMap<String, String> {
    object(v)
        .into_iter()
        .map(|(k, v)| (k, text_of(&v)))
        .collect()
}

fn list_of(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().map(text_of).collect())
        .unwrap_or_default()
}

fn url_of(config: &Object) -> Option<String> {
    ["url", "httpUrl", "serverUrl"]
        .iter()
        .find_map(|k| config.get(*k))
        .map(text_of)
        .filter(|u| !u.is_empty())
}

pub fn is_remote(config: &Object) -> bool {
    url_of(config).is_some()
        || matches!(
            config.get("type").and_then(Value::as_str),
            Some("http" | "sse" | "remote")
        )
}

/// El comando y sus argumentos (OpenCode los guarda juntos en `command`).
pub fn command_line(config: &Object) -> Vec<String> {
    match config.get("command") {
        Some(Value::Array(a)) => a.iter().map(text_of).collect(),
        Some(command) => std::iter::once(text_of(command))
            .chain(list_of(config.get("args")))
            .collect(),
        None => Vec::new(),
    }
}

/// `type: "sse"`, o en Gemini CLI y Qwen Code `url` sin tipo (allí `httpUrl` es HTTP y `url`, SSE).
fn is_sse(config: &Object, agent: Agent) -> bool {
    config.get("type").and_then(Value::as_str) == Some("sse")
        || (matches!(agent, Agent::Gemini | Agent::Qwen)
            && config.contains_key("url")
            && !config.contains_key("httpUrl")
            && !config.contains_key("type"))
}

/// Lo que hace falta para volver a añadir un servidor, sacado de su entrada (con los valores reales).
pub fn spec_from_config(name: &str, config: &Object, agent: Agent) -> Spec {
    let mut env = strings(config.get("environment"));
    env.extend(strings(config.get("env")));
    let mut spec = Spec {
        name: name.to_owned(),
        env,
        ..Spec::default()
    };
    if is_remote(config) {
        spec.remote = true;
        spec.url = url_of(config).unwrap_or_default();
        spec.sse = is_sse(config, agent);
        spec.headers = strings(config.get("headers"));
    } else {
        let mut line = command_line(config).into_iter();
        spec.command = line.next().unwrap_or_default();
        spec.args = line.collect();
    }
    spec
}

fn server(name: &str, agent: Agent, scope: Scope, config: Object, source: &Path) -> Server {
    let remote = is_remote(&config);
    Server {
        name: name.to_owned(),
        agent,
        scope,
        remote,
        target: if remote {
            url_of(&config).unwrap_or_default()
        } else {
            command_line(&config).join(" ")
        },
        config,
        source: source.to_path_buf(),
        disabled: false,
    }
}

pub fn claude_config() -> PathBuf {
    home().join(".claude.json")
}

pub fn codex_config() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".codex"))
        .join("config.toml")
}

pub fn opencode_global_config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("opencode/opencode.json")
}

fn agy_global_config() -> PathBuf {
    home().join(".gemini/config/mcp_config.json")
}

/// El archivo `mcpServers` de Gemini CLI, Qwen Code o Cursor Agent.
pub fn servers_file(agent: Agent, project: Option<&Path>) -> PathBuf {
    let rel = match agent {
        Agent::Cursor => ".cursor/mcp.json",
        Agent::Qwen => ".qwen/settings.json",
        _ => ".gemini/settings.json",
    };
    project
        .map(Path::to_path_buf)
        .unwrap_or_else(home)
        .join(rel)
}

fn toml_to_json(item: &toml_edit::Item) -> Value {
    use toml_edit::Item;
    match item {
        Item::None => Value::Null,
        Item::Value(v) => value_to_json(v),
        Item::Table(t) => Value::Object(
            t.iter()
                .map(|(k, v)| (k.to_owned(), toml_to_json(v)))
                .collect(),
        ),
        Item::ArrayOfTables(a) => Value::Array(
            a.iter()
                .map(|t| toml_to_json(&Item::Table(t.clone())))
                .collect(),
        ),
    }
}

fn value_to_json(v: &toml_edit::Value) -> Value {
    use toml_edit::Value as T;
    match v {
        T::String(s) => s.value().clone().into(),
        T::Integer(i) => (*i.value()).into(),
        T::Float(f) => (*f.value()).into(),
        T::Boolean(b) => (*b.value()).into(),
        T::Datetime(d) => d.value().to_string().into(),
        T::Array(a) => Value::Array(a.iter().map(value_to_json).collect()),
        T::InlineTable(t) => Value::Object(
            t.iter()
                .map(|(k, v)| (k.to_owned(), value_to_json(v)))
                .collect(),
        ),
    }
}

/// `mcp_servers` de un config.toml de Codex, con `http_headers` como `headers`.
pub fn codex_entries(file: &Path) -> Vec<(String, Object)> {
    let Some(doc) = std::fs::read_to_string(file)
        .ok()
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
    else {
        return Vec::new();
    };
    let servers = toml_to_json(doc.as_item());
    object(servers.get("mcp_servers"))
        .into_iter()
        .filter_map(|(name, entry)| {
            let Value::Object(mut entry) = entry else {
                return None;
            };
            if let Some(headers) = entry.shift_remove("http_headers") {
                entry.insert("headers".into(), headers);
            }
            Some((name, entry))
        })
        .collect()
}

/// Servidores de un opencode.json: en `mcp.servers.<nombre>` (2.x) o en `mcp.<nombre>` (1.x).
pub fn opencode_entries(file: &Path) -> Vec<(String, Object)> {
    let mut out = Vec::new();
    for (name, value) in object(read_json(file).get("mcp")) {
        let Value::Object(entry) = value else {
            continue;
        };
        if name == "servers" {
            out.extend(entry.into_iter().map(|(n, e)| (n, object(Some(&e)))));
        } else if ["type", "url", "command"]
            .iter()
            .any(|k| entry.contains_key(*k))
        {
            out.push((name, entry));
        }
    }
    out
}

fn entries(map: Object) -> Vec<(String, Object)> {
    map.into_iter()
        .map(|(n, e)| (n, object(Some(&e))))
        .collect()
}

/// Los de todos los agentes que valen para el proyecto, incluidos los desactivados.
pub fn list(project: Option<&Path>) -> Vec<Server> {
    let mut out = Vec::new();
    let mut add = |agent, scope, source: &Path, found: Vec<(String, Object)>| {
        out.extend(
            found
                .into_iter()
                .map(|(name, config)| server(&name, agent, scope, config, source)),
        );
    };
    let claude_file = claude_config();
    let claude = read_json(&claude_file);
    add(
        Agent::Claude,
        Scope::Global,
        &claude_file,
        entries(object(claude.get("mcpServers"))),
    );
    if let Some(project) = project {
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let here = real(project);
        for (key, data) in object(claude.get("projects")) {
            let found = object(data.get("mcpServers"));
            if !found.is_empty() && real(Path::new(&key)) == here {
                add(Agent::Claude, Scope::Project, &claude_file, entries(found));
            }
        }
        let shared = project.join(".mcp.json");
        add(
            Agent::Claude,
            Scope::Shared,
            &shared,
            entries(mcp_servers(&shared)),
        );
    }
    let global = opencode_global_config();
    add(
        Agent::Opencode,
        Scope::Global,
        &global,
        opencode_entries(&global),
    );
    if let Some(project) = project {
        let file = project.join("opencode.json");
        add(
            Agent::Opencode,
            Scope::Project,
            &file,
            opencode_entries(&file),
        );
    }
    for agent in [Agent::Gemini, Agent::Qwen, Agent::Cursor] {
        let file = servers_file(agent, None);
        add(agent, Scope::Global, &file, entries(mcp_servers(&file)));
        if let Some(project) = project {
            let file = servers_file(agent, Some(project));
            add(agent, Scope::Project, &file, entries(mcp_servers(&file)));
        }
    }
    let agy = agy_global_config();
    add(Agent::Agy, Scope::Global, &agy, entries(mcp_servers(&agy)));
    let codex = codex_config();
    add(Agent::Codex, Scope::Global, &codex, codex_entries(&codex));
    if let Some(project) = project {
        // Las entradas del espejo enseñan la configuración de `.mcp.json`.
        let shared = mirror::shared_servers(project);
        let resolve = |found: Vec<(String, Object)>| {
            found
                .into_iter()
                .map(|(n, e)| (n, mirror::resolve_entry(e, &shared)))
                .collect()
        };
        for file in mirror::agy_project_files(project) {
            add(
                Agent::Agy,
                Scope::Project,
                &file,
                resolve(entries(mcp_servers(&file))),
            );
        }
        let file = mirror::codex_project_config(project);
        add(
            Agent::Codex,
            Scope::Project,
            &file,
            resolve(codex_entries(&file)),
        );
    }
    out.extend(disabled::servers(project));
    out
}

/// El servidor «tutti» que la app anterior registraba en los agentes: no se gestiona aquí.
fn is_app_server(s: &Server) -> bool {
    s.scope == Scope::Global && s.name.eq_ignore_ascii_case("tutti")
}

/// Un grupo por nombre, con todos los agentes (y alcances) donde está.
pub fn groups(servers: Vec<Server>, installed: &[Agent]) -> Vec<Vec<Server>> {
    let mut map: BTreeMap<String, Vec<Server>> = BTreeMap::new();
    for s in servers {
        if installed.contains(&s.agent) && !is_app_server(&s) {
            map.entry(s.name.to_lowercase()).or_default().push(s);
        }
    }
    map.into_values().collect()
}

/// «Clave: valor» o «CLAVE=valor» por línea.
pub fn parse_pairs(text: &str, separators: &[&str]) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (key, value) = separators.iter().find_map(|s| line.split_once(s))?;
            let key = key.trim();
            (!key.is_empty()).then(|| (key.to_owned(), value.trim().to_owned()))
        })
        .collect()
}

/// Divide una línea de argumentos respetando comillas (como una shell sencilla).
pub fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut started = false;
    for ch in text.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            started = true;
        } else if ch.is_whitespace() {
            if started || !current.is_empty() {
                out.push(std::mem::take(&mut current));
                started = false;
            }
        } else {
            current.push(ch);
        }
    }
    if started || !current.is_empty() {
        out.push(current);
    }
    out
}

pub fn quote_arg(a: &str) -> String {
    if a.contains([' ', '\t', '"', '\'']) {
        format!("\"{}\"", a.replace('"', "\\\""))
    } else {
        a.to_owned()
    }
}

pub fn is_secret(key: &str) -> bool {
    let key = key.to_lowercase();
    [
        "key",
        "token",
        "secret",
        "auth",
        "pass",
        "pwd",
        "credential",
    ]
    .iter()
    .any(|s| key.contains(s))
}

pub fn mask(key: &str, value: &str, reveal: bool) -> String {
    if reveal || !is_secret(key) {
        value.to_owned()
    } else {
        "•".repeat(value.chars().count().clamp(4, 12))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_and_pairs() {
        assert_eq!(split_args(r#"-y "a b" '' c"#), ["-y", "a b", "", "c"]);
        let pairs = parse_pairs("Authorization: Bearer x:y\nsin separador", &[": ", ":"]);
        assert_eq!(pairs["Authorization"], "Bearer x:y");
        assert_eq!(pairs.len(), 1);
        assert_eq!(mask("API_KEY", "abc", false), "••••");
        assert_eq!(mask("HOST", "abc", false), "abc");
    }

    #[test]
    fn reads_codex_and_opencode_files() {
        let dir = std::env::temp_dir().join(format!("tutti-mcp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let toml = dir.join("config.toml");
        std::fs::write(
            &toml,
            "model = \"x\"\n[mcp_servers.a]\ncommand = \"npx\"\nargs = [\"-y\"]\n[mcp_servers.b]\nurl = \"https://b\"\n[mcp_servers.b.http_headers]\nX = \"1\"\n",
        )
        .unwrap();
        let found = codex_entries(&toml);
        assert_eq!(command_line(&found[0].1), ["npx", "-y"]);
        assert_eq!(found[1].1["headers"]["X"], "1");
        let json = dir.join("opencode.json");
        std::fs::write(
            &json,
            r#"{"mcp":{"servers":{"n":{"command":["a","b"]}},"o":{"type":"remote","url":"u"}}}"#,
        )
        .unwrap();
        let names: Vec<String> = opencode_entries(&json).into_iter().map(|e| e.0).collect();
        assert_eq!(names, ["n", "o"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
