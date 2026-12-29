//! GitHub Copilot en el editor: habla con su servidor de lenguaje (`bridge/node_modules`) para
//! iniciar sesión con GitHub y pedir la sugerencia que se muestra junto al cursor.
//!
//! La sesión la guarda el propio servidor; Tutti no ve el token. Con Copilot apagado no se arranca
//! nada y no sale código del equipo.

use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::functions::ai::usage::{Limit, Usage};
use crate::functions::editor::lsp::{Wake, read_message, uri, write_message};
use crate::functions::{ai::bridge, mcp, system::prefs, system::storage};
use crate::i18n::{t, tv};

const SERVER: &str = "node_modules/@github/copilot-language-server/dist/language-server.js";
/// Cuánto hay que dejar de escribir para pedir una sugerencia: el plan gratuito tiene un cupo.
const PAUSE: Duration = Duration::from_millis(500);
/// Por encima de este tamaño no se envía el archivo.
const MAX_BYTES: usize = 512 * 1024;
const INITIALIZE: u64 = 1;
/// Cada cuánto se vuelve a preguntar el cupo.
const QUOTA_REFRESH: Duration = Duration::from_secs(60);

/// En qué punto está la sesión con GitHub.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Auth {
    #[default]
    Starting,
    SignedOut,
    /// Hay que escribir `code` en `url`; `waiting` cuando ya se abrió y se espera a GitHub.
    Code {
        code: String,
        url: String,
        waiting: bool,
    },
    SignedIn(String),
    /// La cuenta existe, pero no tiene acceso a Copilot.
    NoAccess(String),
    Failed(String),
}

/// Lo que se propone escribir en un archivo.
#[derive(Clone, PartialEq, Debug)]
pub struct Suggestion {
    pub path: PathBuf,
    /// El texto y el cursor (en bytes) para los que se pidió: si cambian, ya no vale.
    pub text: String,
    pub cursor: usize,
    /// Lo que se pone en el cursor, en lugar de lo que hay hasta `end`.
    pub insert: String,
    pub end: usize,
    /// La respuesta tal cual, para decirle al servidor qué se mostró y qué se aceptó.
    item: Value,
}

/// Lo que se está esperando que conteste el servidor.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Waiting {
    Status,
    SignIn,
    Finish,
    SignOut,
    Completion,
    Quota,
}

/// El servidor en marcha.
struct Client {
    child: Option<Child>,
    outbox: Sender<Value>,
    inbox: Receiver<Option<Value>>,
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// El archivo en el que se está escribiendo.
struct Watched {
    path: PathBuf,
    text: String,
    cursor: usize,
    /// Desde cuándo está así, si hay que pedir una sugerencia.
    changed: Option<Instant>,
}

pub struct Copilot {
    enabled: bool,
    client: Option<Client>,
    root: Option<PathBuf>,
    ready: bool,
    auth: Auth,
    /// Lo último que avisó el servidor (cupo agotado, sin conexión…).
    warning: Option<String>,
    notice: Option<String>,
    next: u64,
    pending: HashMap<u64, Waiting>,
    /// Los archivos que ya conoce el servidor, con su texto y versión.
    open: HashMap<PathBuf, (String, i64)>,
    watched: Option<Watched>,
    /// La petición en curso: su número, y el archivo, texto y cursor de ese momento.
    asked: Option<(u64, PathBuf, String, usize)>,
    suggestion: Option<Suggestion>,
    shown: bool,
    /// El cupo del plan (o que no se pudo leer) y cuándo se pidió.
    quota: Option<Result<Value, ()>>,
    quota_asked: Option<Instant>,
}

impl Default for Copilot {
    fn default() -> Self {
        Self::with(prefs::copilot_enabled())
    }
}

impl Copilot {
    fn with(enabled: bool) -> Self {
        Self {
            enabled,
            client: None,
            root: None,
            ready: false,
            auth: Auth::Starting,
            warning: None,
            notice: None,
            next: INITIALIZE + 1,
            pending: HashMap::new(),
            open: HashMap::new(),
            watched: None,
            asked: None,
            suggestion: None,
            shown: false,
            quota: None,
            quota_asked: None,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn auth(&self) -> &Auth {
        &self.auth
    }

    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// Un mensaje del servidor para enseñar una vez.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        storage::set_setting("copilot_enabled", enabled.into());
        *self = Self::with(enabled);
    }

    /// Vuelve a arrancar el servidor tras un fallo.
    pub fn retry(&mut self) {
        *self = Self::with(self.enabled);
    }

    /// Arranca el servidor si toca y atiende lo que haya contestado.
    pub fn sync(&mut self, root: Option<&Path>, wake: &Wake) {
        if !self.enabled {
            return;
        }
        if self.root.as_deref() != root {
            self.retry();
            self.root = root.map(Path::to_path_buf);
        }
        if self.client.is_none() && !matches!(self.auth, Auth::Failed(_)) {
            match start(root, wake.clone()) {
                Ok(client) => {
                    self.client = Some(client);
                    self.initialize();
                }
                Err(e) => self.auth = Auth::Failed(e),
            }
        }
        while let Some(message) = self.client.as_ref().and_then(|c| c.inbox.try_recv().ok()) {
            match message {
                Some(message) => self.handle(&message),
                // Se cerró: no se reintenta solo.
                None => {
                    self.client = None;
                    self.ready = false;
                    self.suggestion = None;
                    self.auth = Auth::Failed(t("cp.stopped").into());
                }
            }
        }
    }

    fn send(&self, message: Value) {
        if let Some(client) = &self.client {
            let _ = client.outbox.send(message);
        }
    }

    fn notify(&self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn request(&mut self, kind: Waiting, method: &str, params: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        self.pending.insert(id, kind);
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    fn initialize(&self) {
        let editor = json!({ "name": "Tutti", "version": env!("CARGO_PKG_VERSION") });
        let folders: Vec<Value> = self
            .root
            .iter()
            .map(|root| json!({ "uri": uri(root), "name": "tutti" }))
            .collect();
        self.send(json!({
            "jsonrpc": "2.0", "id": INITIALIZE, "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "workspaceFolders": folders,
                "capabilities": {
                    "workspace": { "workspaceFolders": true },
                    "window": { "showDocument": { "support": true } }
                },
                "initializationOptions": {
                    "editorInfo": editor,
                    "editorPluginInfo": editor
                }
            }
        }));
    }

    fn check_status(&mut self) {
        if !self.pending.values().any(|w| *w == Waiting::Status) {
            self.request(Waiting::Status, "checkStatus", json!({}));
        }
    }

    /// Pide a GitHub el código para iniciar sesión.
    pub fn sign_in(&mut self) {
        if self.ready {
            self.auth = Auth::Starting;
            self.request(Waiting::SignIn, "signIn", json!({}));
        }
    }

    /// El código ya está copiado y la página abierta: se espera a que se autorice.
    pub fn finish_sign_in(&mut self) {
        let Auth::Code { waiting, .. } = &mut self.auth else {
            return;
        };
        if std::mem::replace(waiting, true) {
            return;
        }
        self.request(
            Waiting::Finish,
            "workspace/executeCommand",
            json!({ "command": "github.copilot.finishDeviceFlow", "arguments": [] }),
        );
    }

    pub fn sign_out(&mut self) {
        if self.ready {
            self.suggestion = None;
            self.quota = None;
            self.quota_asked = None;
            self.request(Waiting::SignOut, "signOut", json!({}));
        }
    }

    fn handle(&mut self, message: &Value) {
        let id = message["id"].as_u64();
        match message["method"].as_str() {
            Some(method) => self.asked_by_server(method, message),
            None if id == Some(INITIALIZE) => {
                self.notify("initialized", json!({}));
                self.notify(
                    "workspace/didChangeConfiguration",
                    json!({ "settings": { "telemetry": { "telemetryLevel": "off" } } }),
                );
                self.ready = true;
                self.check_status();
            }
            None => {
                let Some((id, kind)) = id.and_then(|id| Some((id, self.pending.remove(&id)?)))
                else {
                    return;
                };
                self.answered(id, kind, message);
            }
        }
    }

    /// Preguntas y avisos del servidor.
    fn asked_by_server(&mut self, method: &str, message: &Value) {
        let params = &message["params"];
        let result = match method {
            "didChangeStatus" => {
                let kind = params["kind"].as_str().unwrap_or_default();
                let text = params["message"].as_str().unwrap_or_default();
                self.warning = (kind == "Warning" && !text.is_empty()).then(|| text.to_owned());
                if kind == "Normal" && !matches!(self.auth, Auth::SignedIn(_)) && self.ready {
                    self.check_status();
                }
                return;
            }
            "workspace/configuration" => {
                let items = params["items"].as_array().map_or(0, Vec::len);
                Value::Array(vec![Value::Null; items])
            }
            // La página la abre el diálogo: así no salen dos.
            "window/showDocument" => json!({ "success": true }),
            "window/showMessageRequest" => {
                self.notice = params["message"].as_str().map(str::to_owned);
                Value::Null
            }
            _ => Value::Null,
        };
        if let Some(id) = message.get("id") {
            self.send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
        }
    }

    fn answered(&mut self, id: u64, kind: Waiting, message: &Value) {
        let result = &message["result"];
        let error = message["error"]["message"].as_str();
        match kind {
            Waiting::Completion => {
                let Some((asked, path, text, cursor)) = self.asked.take() else {
                    return;
                };
                // Contestó a una anterior: se sigue esperando la última.
                if asked != id {
                    self.asked = Some((asked, path, text, cursor));
                    return;
                }
                self.shown = false;
                self.suggestion = result["items"]
                    .as_array()
                    .and_then(|items| items.first())
                    .and_then(|item| suggestion(path, text, cursor, item));
                if error.is_some_and(|e| e.contains("NotSignedIn")) {
                    self.check_status();
                }
            }
            Waiting::Status | Waiting::Finish => match error {
                Some(e) => self.auth = Auth::Failed(tv("cp.error", &[("error", e)])),
                None => self.auth = auth_of(result),
            },
            Waiting::SignIn => {
                let code = result["userCode"].as_str();
                self.auth = match (code, error) {
                    (Some(code), _) => Auth::Code {
                        code: code.to_owned(),
                        url: result["verificationUri"]
                            .as_str()
                            .unwrap_or("https://github.com/login/device")
                            .to_owned(),
                        waiting: false,
                    },
                    (None, Some(e)) => Auth::Failed(tv("cp.error", &[("error", e)])),
                    // Ya había sesión.
                    (None, None) => auth_of(result),
                };
            }
            Waiting::SignOut => self.auth = Auth::SignedOut,
            Waiting::Quota => {
                self.quota = Some(match error {
                    Some(_) => Err(()),
                    None => Ok(result.clone()),
                });
            }
        }
    }

    /// Vuelve a preguntar el cupo si lo que se sabe es viejo. Solo mientras se está mirando.
    pub fn refresh_quota(&mut self, now: Instant) {
        let due = self
            .quota_asked
            .is_none_or(|at| now.saturating_duration_since(at) >= QUOTA_REFRESH);
        if due && self.ready && matches!(self.auth, Auth::SignedIn(_)) {
            self.quota_asked = Some(now);
            self.request(Waiting::Quota, "checkQuota", json!({}));
        }
    }

    /// Su tarjeta en el apartado de consumo; `None` con Copilot apagado.
    pub fn usage(&self) -> Option<Usage> {
        if !self.enabled {
            return None;
        }
        let mut limits = Vec::new();
        let note = match (&self.auth, &self.quota) {
            (Auth::Starting, _) => t("cp.starting").to_owned(),
            (Auth::SignedOut | Auth::Code { .. }, _) => t("cp.signedOut").to_owned(),
            (Auth::NoAccess(_), _) => t("cp.noAccess").to_owned(),
            (Auth::Failed(error), _) => error.clone(),
            (Auth::SignedIn(_), None) => t("us.reading").to_owned(),
            (Auth::SignedIn(_), Some(Err(()))) => t("cp.quotaFailed").to_owned(),
            (Auth::SignedIn(_), Some(Ok(quota))) => {
                limits = limits_of(quota);
                t("cp.unlimited").to_owned()
            }
        };
        Some(Usage {
            name: "GitHub Copilot".into(),
            command: "copilot".into(),
            limits,
            window: None,
            note,
            // La cuenta de GitHub con la que se inició sesión.
            email: match &self.auth {
                Auth::SignedIn(user) | Auth::NoAccess(user) => user.clone(),
                _ => String::new(),
            },
        })
    }

    /// Mira dónde se está escribiendo (`None` si no se está) y, tras una pausa, pide una
    /// sugerencia. Devuelve cuánto falta para volver a mirar.
    pub fn observe(
        &mut self,
        caret: Option<(&Path, &str, usize)>,
        now: Instant,
    ) -> Option<Duration> {
        let Some((path, text, cursor)) = caret else {
            self.watched = None;
            self.suggestion = None;
            self.asked = None;
            return None;
        };
        if !matches!(self.auth, Auth::SignedIn(_)) || text.len() > MAX_BYTES || private(path) {
            return None;
        }
        let same_file = self.watched.as_ref().is_some_and(|w| w.path == path);
        let edited = same_file && self.watched.as_ref().is_some_and(|w| w.text != text);
        let moved = !same_file || self.watched.as_ref().is_some_and(|w| w.cursor != cursor);
        if !same_file || edited || moved {
            self.suggestion = None;
            self.asked = None;
            // Solo al escribir: pasearse por el código no gasta cupo.
            self.watched = Some(Watched {
                path: path.to_path_buf(),
                text: text.to_owned(),
                cursor,
                changed: edited.then_some(now),
            });
        }
        let watched = self.watched.as_mut()?;
        let waited = now.saturating_duration_since(watched.changed?);
        if waited < PAUSE {
            return Some(PAUSE - waited);
        }
        watched.changed = None;
        if fits(text, cursor) {
            self.complete(path, text, cursor);
        }
        None
    }

    fn complete(&mut self, path: &Path, text: &str, cursor: usize) {
        let document = uri(path);
        let version = match self.open.get_mut(path) {
            None => {
                self.open.insert(path.to_path_buf(), (text.to_owned(), 1));
                self.notify(
                    "textDocument/didOpen",
                    json!({ "textDocument": {
                        "uri": document, "languageId": language(path), "version": 1, "text": text
                    }}),
                );
                1
            }
            Some((known, version)) => {
                if known != text {
                    *known = text.to_owned();
                    *version += 1;
                    let version = *version;
                    self.notify(
                        "textDocument/didChange",
                        json!({
                            "textDocument": { "uri": document, "version": version },
                            "contentChanges": [{ "text": text }]
                        }),
                    );
                    version
                } else {
                    *version
                }
            }
        };
        self.notify(
            "textDocument/didFocus",
            json!({ "textDocument": { "uri": document } }),
        );
        let tabs = text.lines().any(|line| line.starts_with('\t'));
        let (line, character) = position(text, cursor);
        let id = self.request(
            Waiting::Completion,
            "textDocument/inlineCompletion",
            json!({
                "textDocument": { "uri": document, "version": version },
                "position": { "line": line, "character": character },
                "context": { "triggerKind": 2 },
                "formattingOptions": { "tabSize": 4, "insertSpaces": !tabs }
            }),
        );
        self.asked = Some((id, path.to_path_buf(), text.to_owned(), cursor));
    }

    pub fn suggestion(&self) -> Option<&Suggestion> {
        self.suggestion.as_ref()
    }

    /// La sugerencia está a la vista.
    pub fn shown(&mut self) {
        if let Some(suggestion) = &self.suggestion
            && !self.shown
        {
            self.notify(
                "textDocument/didShowCompletion",
                json!({ "item": suggestion.item }),
            );
            self.shown = true;
        }
    }

    pub fn accepted(&mut self) {
        let Some(suggestion) = self.suggestion.take() else {
            return;
        };
        let command = &suggestion.item["command"];
        if command.is_object() {
            let id = self.next;
            self.next += 1;
            self.send(json!({
                "jsonrpc": "2.0", "id": id, "method": "workspace/executeCommand",
                "params": { "command": command["command"], "arguments": command["arguments"] }
            }));
        }
    }

    pub fn dismiss(&mut self) {
        self.suggestion = None;
    }
}

fn start(root: Option<&Path>, wake: Wake) -> Result<Client, String> {
    let script = bridge::folder()
        .map(|dir| dir.join(SERVER))
        .filter(|script| script.is_file())
        .ok_or_else(|| t("cp.missing").to_owned())?;
    let mut command = Command::new(crate::functions::system::bundle::node());
    crate::functions::system::bundle::quiet(&mut command);
    command
        .arg(script)
        .arg("--stdio")
        .env("PATH", mcp::extended_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(root) = root {
        command.current_dir(root);
    }
    let mut child = command.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => t("br.noNode").to_owned(),
        _ => tv("cp.error", &[("error", &e.to_string())]),
    })?;
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return Err(t("cp.stopped").into());
    };
    // Escribir y leer van en sus hilos: un servidor atascado no congela la ventana.
    let (outbox, messages) = channel::<Value>();
    std::thread::spawn(move || {
        for message in messages {
            if write_message(&mut input, &message).is_err() {
                break;
            }
        }
    });
    let (received, inbox) = channel();
    std::thread::spawn(move || {
        let mut output = BufReader::new(output);
        while let Some(message) = read_message(&mut output) {
            if received.send(Some(message)).is_err() {
                return;
            }
            wake();
        }
        let _ = received.send(None);
        wake();
    });
    Ok(Client {
        child: Some(child),
        outbox,
        inbox,
    })
}

/// La sesión que describe una respuesta de estado.
fn auth_of(result: &Value) -> Auth {
    let user = result["user"].as_str().unwrap_or_default().to_owned();
    match result["status"].as_str() {
        Some("OK" | "AlreadySignedIn" | "MaybeOk" | "MaybeOK") => Auth::SignedIn(user),
        Some("NotAuthorized") => Auth::NoAccess(user),
        _ => Auth::SignedOut,
    }
}

/// Lo gastado de cada cupo con límite.
fn limits_of(quota: &Value) -> Vec<Limit> {
    let resets_at = quota["resetDateUtc"]
        .as_str()
        .or_else(|| quota["resetDate"].as_str())
        .and_then(date_ms)
        .unwrap_or(0);
    // En el plan gratuito las solicitudes premium no existen (llegan como agotadas).
    let free = quota["copilotPlan"] == "free";
    [
        ("completions", "cp.completions"),
        ("chat", "cp.chat"),
        ("premiumInteractions", "cp.premium"),
    ]
    .into_iter()
    .filter(|(key, _)| !(free && *key == "premiumInteractions"))
    .filter_map(|(key, label)| {
        let one = &quota[key];
        if one["unlimited"].as_bool() == Some(true) {
            return None;
        }
        let left = one["percentRemaining"].as_f64()?;
        Some(Limit {
            label: t(label).to_owned(),
            percent: (100.0 - left).clamp(0.0, 100.0) as f32,
            resets_at,
        })
    })
    .collect()
}

/// El comienzo (UTC) del día de una fecha «2026-01-31…», en milisegundos desde 1970.
fn date_ms(date: &str) -> Option<u64> {
    let mut parts = date.get(..10)?.split('-').map(str::parse::<u64>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Días desde 1970 contando años que empiezan en marzo (algoritmo de H. Hinnant).
    let year = if month <= 2 { year - 1 } else { year };
    let of_era = year % 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = year / 400 * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some(days * 86_400_000)
}

/// Línea y columna del byte `at`; la columna en unidades UTF-16, como pide LSP.
fn position(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..at];
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (
        before.matches('\n').count(),
        before[start..].encode_utf16().count(),
    )
}

/// El byte de una posición de LSP.
fn offset(text: &str, position: &Value) -> Option<usize> {
    let line = position["line"].as_u64()? as usize;
    let character = position["character"].as_u64()? as usize;
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let mut units = 0;
    for (i, c) in text[start..].char_indices() {
        if units >= character || c == '\n' || c == '\r' {
            return Some(start + i);
        }
        units += c.len_utf16();
    }
    Some(text.len())
}

/// Solo se sugiere si tras el cursor no queda en la línea más que cierres y espacios: el texto
/// gris se pinta encima y no puede apartar código.
fn fits(text: &str, cursor: usize) -> bool {
    text[cursor..]
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .all(|c| c.is_whitespace() || ")]}>\"'`,;:".contains(c))
}

/// Lo que una respuesta añade en el cursor, si se puede mostrar.
pub(crate) fn suggestion(
    path: PathBuf,
    text: String,
    cursor: usize,
    item: &Value,
) -> Option<Suggestion> {
    let full = item["insertText"].as_str()?.replace("\r\n", "\n");
    let range = &item["range"];
    let (start, end) = match range.is_object() {
        true => (
            offset(&text, &range["start"])?,
            offset(&text, &range["end"])?,
        ),
        false => (cursor, cursor),
    };
    if start > cursor || end < cursor {
        return None;
    }
    let mut insert = full.strip_prefix(&text[start..cursor])?.to_owned();
    if insert.is_empty() {
        return None;
    }
    if text.contains("\r\n") {
        insert = insert.replace('\n', "\r\n");
    }
    Some(Suggestion {
        path,
        text,
        cursor,
        insert,
        end,
        item: item.clone(),
    })
}

/// Archivos que suelen guardar secretos: nunca se envían.
fn private(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.starts_with(".env")
        || [".pem", ".key", ".p12", ".pfx"]
            .iter()
            .any(|end| name.ends_with(end))
        || [
            ".mcp.json",
            ".netrc",
            ".npmrc",
            "credentials",
            "credentials.json",
            "id_rsa",
            "id_ed25519",
            "secrets.json",
        ]
        .contains(&name.as_str())
        || storage::config_dir().is_some_and(|dir| path.starts_with(dir))
}

/// El identificador de lenguaje que espera el servidor.
fn language(path: &Path) -> String {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "rs" => "rust",
        "py" => "python",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "ts" => "typescript",
        "tsx" => "typescriptreact",
        "md" => "markdown",
        "sh" | "bash" | "zsh" => "shellscript",
        "yml" => "yaml",
        "h" => "c",
        "cc" | "hpp" => "cpp",
        "cs" => "csharp",
        "rb" => "ruby",
        "kt" => "kotlin",
        "" => "plaintext",
        other => other,
    }
    .to_owned()
}

#[cfg(test)]
#[path = "../../../tests/functions/ai/copilot.rs"]
mod tests;
