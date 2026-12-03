//! Cliente LSP mínimo: arranca el servidor de cada lenguaje (si está instalado), le cuenta qué
//! archivos hay abiertos y recoge sus errores y avisos.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::problems::Problem;

struct Server {
    program: &'static str,
    args: &'static [&'static str],
}

/// El servidor de un archivo y el identificador de lenguaje que espera.
fn server_for(path: &Path) -> Option<(Server, &'static str)> {
    let server = |program, args| Server { program, args };
    let stdio: &[&str] = &["--stdio"];
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let ts = || server("typescript-language-server", stdio);
    let clangd = || server("clangd", &[]);
    Some(match extension.as_str() {
        "rs" => (server("rust-analyzer", &[]), "rust"),
        "py" => (server("pyright-langserver", stdio), "python"),
        "go" => (server("gopls", &[]), "go"),
        "ts" => (ts(), "typescript"),
        "tsx" => (ts(), "typescriptreact"),
        "js" | "mjs" | "cjs" => (ts(), "javascript"),
        "jsx" => (ts(), "javascriptreact"),
        "c" | "h" => (clangd(), "c"),
        "cpp" | "cc" | "hpp" => (clangd(), "cpp"),
        _ => return None,
    })
}

/// Se llama (desde otro hilo) cuando hay novedades.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Shared {
    ready: AtomicBool,
    dead: AtomicBool,
    diagnostics: Mutex<HashMap<PathBuf, Vec<Problem>>>,
}

struct Open {
    text: String,
    version: i64,
}

struct Client {
    child: Child,
    /// Los mensajes los escribe otro hilo: un servidor atascado no congela la ventana.
    outbox: Sender<Value>,
    shared: Arc<Shared>,
    open: HashMap<PathBuf, Open>,
}

impl Client {
    fn start(server: &Server, root: &Path, wake: Wake) -> Option<Self> {
        let mut child = Command::new(server.program)
            .args(server.args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut input = child.stdin.take()?;
        let output = child.stdout.take()?;
        let (outbox, messages) = channel::<Value>();
        std::thread::spawn(move || {
            for message in messages {
                if write_message(&mut input, &message).is_err() {
                    break;
                }
            }
        });
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        let reply = outbox.clone();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Some(message) = read_message(&mut output) {
                handle(&message, &state, &reply);
                wake();
            }
            state.dead.store(true, Ordering::Release);
            wake();
        });
        let root_uri = uri(root);
        let _ = outbox.send(json!({
            "jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": root_uri,
                "workspaceFolders": [{ "uri": root_uri, "name": "tutti" }],
                "capabilities": {
                    "textDocument": {
                        "publishDiagnostics": {},
                        "synchronization": { "didSave": true }
                    }
                }
            }
        }));
        Some(Self {
            child,
            outbox,
            shared,
            open: HashMap::new(),
        })
    }

    fn notify(&self, method: &str, params: Value) {
        let _ = self
            .outbox
            .send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn sync(&mut self, path: &Path, language: &str, text: &str) {
        match self.open.get_mut(path) {
            None => {
                self.open.insert(
                    path.to_path_buf(),
                    Open {
                        text: text.to_owned(),
                        version: 1,
                    },
                );
                self.notify(
                    "textDocument/didOpen",
                    json!({ "textDocument": {
                        "uri": uri(path), "languageId": language, "version": 1, "text": text
                    }}),
                );
            }
            Some(open) if open.text != text => {
                open.text = text.to_owned();
                open.version += 1;
                let version = open.version;
                self.notify(
                    "textDocument/didChange",
                    json!({
                        "textDocument": { "uri": uri(path), "version": version },
                        "contentChanges": [{ "text": text }]
                    }),
                );
            }
            Some(_) => {}
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn handle(message: &Value, shared: &Shared, reply: &Sender<Value>) {
    let send = |value| {
        let _ = reply.send(value);
    };
    match (message.get("id"), message["method"].as_str()) {
        // Respuesta a `initialize`.
        (Some(id), None) if *id == 0 => {
            send(json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
            shared.ready.store(true, Ordering::Release);
        }
        // Preguntas del servidor: se contestan vacías para que no se quede esperando.
        (Some(id), Some(method)) => {
            let result = if method == "workspace/configuration" {
                let items = message["params"]["items"].as_array().map_or(0, Vec::len);
                Value::Array(vec![Value::Null; items])
            } else {
                Value::Null
            };
            send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
        }
        (None, Some("textDocument/publishDiagnostics")) => {
            let params = &message["params"];
            let Some(path) = params["uri"].as_str().and_then(path_of) else {
                return;
            };
            let found = problems_of(&path, &params["diagnostics"]);
            if let Ok(mut all) = shared.diagnostics.lock() {
                all.insert(path, found);
            }
        }
        _ => {}
    }
}

/// Solo errores (1) y avisos (2); las sugerencias no cuentan.
fn problems_of(path: &Path, diagnostics: &Value) -> Vec<Problem> {
    let Some(list) = diagnostics.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|d| {
            let severity = d["severity"].as_u64().unwrap_or(1);
            (severity <= 2).then(|| Problem {
                path: path.to_path_buf(),
                message: d["message"]
                    .as_str()
                    .unwrap_or_default()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
                line: d["range"]["start"]["line"].as_u64().map(|n| n as usize + 1),
                warning: severity == 2,
            })
        })
        .collect()
}

fn write_message(out: &mut impl Write, message: &Value) -> std::io::Result<()> {
    let body = message.to_string();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()
}

fn read_message(input: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let length = length.filter(|&n| n < 64 * 1024 * 1024)?;
    let mut body = vec![0; length];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn path_of(uri: &str) -> Option<PathBuf> {
    let mut bytes = uri.strip_prefix("file://")?.bytes();
    let mut out = Vec::new();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    Some(PathBuf::from(String::from_utf8(out).ok()?))
}

/// Los servidores del proyecto abierto.
#[derive(Default)]
pub struct Lsp {
    root: Option<PathBuf>,
    /// Por programa; `None` si no se pudo arrancar (no se reintenta).
    clients: HashMap<&'static str, Option<Client>>,
}

impl Lsp {
    /// Pone al día los servidores con los archivos abiertos (`open`) y los recién guardados.
    pub fn sync<'a>(
        &mut self,
        root: Option<&Path>,
        open: impl Iterator<Item = (&'a Path, &'a str)>,
        saved: &[PathBuf],
        wake: &Wake,
    ) {
        if self.root.as_deref() != root {
            self.clients.clear();
            self.root = root.map(Path::to_path_buf);
        }
        let Some(root) = root else {
            return;
        };
        let mut present = Vec::new();
        for (path, text) in open {
            let Some((server, language)) = server_for(path) else {
                continue;
            };
            present.push(path.to_path_buf());
            let client = self
                .clients
                .entry(server.program)
                .or_insert_with(|| Client::start(&server, root, wake.clone()));
            if let Some(client) = client
                && client.shared.ready.load(Ordering::Acquire)
            {
                client.sync(path, language, text);
            }
        }
        for client in self.clients.values_mut().flatten() {
            let closed: Vec<PathBuf> = client
                .open
                .keys()
                .filter(|p| !present.contains(p))
                .cloned()
                .collect();
            for path in closed {
                client.open.remove(&path);
                client.notify(
                    "textDocument/didClose",
                    json!({ "textDocument": { "uri": uri(&path) } }),
                );
            }
            for path in saved.iter().filter(|p| client.open.contains_key(*p)) {
                client.notify(
                    "textDocument/didSave",
                    json!({ "textDocument": { "uri": uri(path) } }),
                );
            }
        }
    }

    /// Errores y avisos de los archivos del proyecto.
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        for client in self.clients.values().flatten() {
            if client.shared.dead.load(Ordering::Acquire) {
                continue;
            }
            if let Ok(all) = client.shared.diagnostics.lock() {
                out.extend(
                    all.iter()
                        .filter(|(path, _)| self.root.as_ref().is_some_and(|r| path.starts_with(r)))
                        .flat_map(|(_, list)| list.iter().cloned()),
                );
            }
        }
        out.sort_by(|a, b| (a.warning, &a.path, a.line).cmp(&(b.warning, &b.path, b.line)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un servidor de mentira: contesta a `initialize`, pregunta la configuración y, al abrir un
    /// archivo, publica un error en su primera línea.
    const FAKE: &str = r#"
import json, sys
def read():
    n = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line: sys.exit()
        if line == b"\r\n": break
        n = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(n))
def send(m):
    body = json.dumps(m).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
while True:
    m = read()
    if m.get("method") == "initialize":
        send({"jsonrpc": "2.0", "id": m["id"], "result": {"capabilities": {}}})
        send({"jsonrpc": "2.0", "id": 7, "method": "workspace/configuration", "params": {"items": [{}]}})
    if m.get("method") == "textDocument/didOpen":
        uri = m["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri,
            "diagnostics": [{"severity": 1, "message": "roto", "range": {"start": {"line": 0}}}]}})
"#;

    #[test]
    fn talks_to_a_server_and_collects_its_errors() {
        if Command::new("python3").arg("--version").output().is_err() {
            return;
        }
        let root = std::env::temp_dir();
        let server = Server {
            program: "python3",
            args: &["-c", FAKE],
        };
        let mut client = Client::start(&server, &root, Arc::new(|| {})).unwrap();
        let wait = |done: &dyn Fn() -> bool| {
            for _ in 0..500 {
                if done() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("el servidor no contestó");
        };
        wait(&|| client.shared.ready.load(Ordering::Acquire));
        let file = root.join("a.rs");
        client.sync(&file, "rust", "fn");
        let shared = client.shared.clone();
        wait(&|| !shared.diagnostics.lock().unwrap().is_empty());
        assert_eq!(shared.diagnostics.lock().unwrap()[&file][0].message, "roto");
    }

    #[test]
    fn uris_round_trip() {
        let path = Path::new("/tmp/con espacio/ñ#.rs");
        assert_eq!(path_of(&uri(path)).as_deref(), Some(path));
    }

    #[test]
    fn messages_round_trip_and_hints_are_ignored() {
        let mut buffer = Vec::new();
        let message = json!({ "a": "ñ" });
        write_message(&mut buffer, &message).unwrap();
        assert_eq!(read_message(&mut buffer.as_slice()), Some(message));

        let found = problems_of(
            Path::new("a.rs"),
            &json!([
                { "severity": 2, "message": "sin usar\ndetalle", "range": { "start": { "line": 4 } } },
                { "severity": 4, "message": "pista" }
            ]),
        );
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].warning, found[0].line), (true, Some(5)));
        assert_eq!(found[0].message, "sin usar");
    }
}
