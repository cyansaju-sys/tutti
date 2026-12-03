//! Probar un servidor MCP: conectar como un agente (initialize + tools/list) y devolver sus herramientas.
//! Local: JSON-RPC por stdin/stdout. Remoto: Streamable HTTP (JSON o SSE) y, si no lo admite, SSE antiguo.
//! Bloquea: llamar desde un hilo.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use ureq::http::Response;
use ureq::{Agent, Body};

use super::{Spec, extended_path};

pub struct Tool {
    pub name: String,
    pub description: String,
}

pub struct Probe {
    pub ok: bool,
    pub message: String,
    pub tools: Vec<Tool>,
    pub ms: u128,
}

const PROTOCOL: &str = "2025-11-25";
const TIMEOUT: Duration = Duration::from_secs(20);
const TIMED_OUT: &str = "No respondió a tiempo";
const NO_REPLY: &str = "El servidor no contestó";

type Tools = Result<Vec<Tool>, String>;

fn init_message() -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "tutti", "version": "1.0.0" } } })
}

fn initialized() -> Value {
    json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
}

fn list_message() -> Value {
    json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })
}

fn failure(msg: &Value) -> Option<String> {
    msg.get("error")
        .map(|e| e["message"].as_str().unwrap_or("error").to_owned())
}

/// La respuesta de tools/list; un servidor sin herramientas puede contestar «método no encontrado».
fn listed(msg: &Value) -> Tools {
    if let Some(error) = failure(msg) {
        return if msg["error"]["code"] == -32601 {
            Ok(Vec::new())
        } else {
            Err(error)
        };
    }
    Ok(msg["result"]["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            Some(Tool {
                name: t["name"].as_str().filter(|n| !n.is_empty())?.to_owned(),
                description: t["description"]
                    .as_str()
                    .and_then(|d| d.lines().next())
                    .unwrap_or_default()
                    .to_owned(),
            })
        })
        .collect())
}

/// `${VAR}` y `${VAR:-por defecto}`, como los expande Claude Code en `.mcp.json`.
pub fn expand_vars(text: &str, var: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("${") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let found = after.find('}').and_then(|end| {
            let inner = &after[..end];
            let (name, default) = match inner.split_once(":-") {
                Some((n, d)) => (n, Some(d)),
                None => (inner, None),
            };
            let valid = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            valid.then(|| {
                let value = var(name)
                    .or_else(|| default.map(str::to_owned))
                    .unwrap_or_default();
                (value, end + 1)
            })
        });
        match found {
            Some((value, used)) => {
                out.push_str(&value);
                rest = &after[used..];
            }
            None => {
                out.push_str("${");
                rest = after;
            }
        }
    }
    out + rest
}

fn expand(spec: &Spec) -> Spec {
    let x = |s: &str| expand_vars(s, &|n| std::env::var(n).ok());
    Spec {
        url: x(&spec.url),
        command: x(&spec.command),
        args: spec.args.iter().map(|a| x(a)).collect(),
        env: spec.env.iter().map(|(k, v)| (k.clone(), x(v))).collect(),
        headers: spec
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), x(v)))
            .collect(),
        ..spec.clone()
    }
}

/// Las líneas de un lector, por un canal: así se puede esperar con plazo.
fn lines_of(reader: impl Read + Send + 'static) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn local(spec: &Spec, cwd: Option<&Path>, timeout: Duration) -> Tools {
    let path = extended_path();
    let program = std::env::split_paths(&path)
        .map(|d| d.join(&spec.command))
        .find(|p| p.is_file())
        .unwrap_or_else(|| spec.command.clone().into());
    let mut command = Command::new(program);
    command
        .args(&spec.args)
        .env("PATH", path)
        .envs(&spec.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().map(lines_of);
    let stderr = child.stderr.take().map(lines_of);
    let result = (|| {
        let (Some(mut stdin), Some(stdout)) = (stdin, stdout) else {
            return Err(NO_REPLY.to_owned());
        };
        let mut send = |m: Value| {
            let _ = writeln!(stdin, "{m}").and_then(|()| stdin.flush());
        };
        let deadline = Instant::now() + timeout;
        send(init_message());
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = match stdout.recv_timeout(left) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(TIMED_OUT.to_owned()),
                // Se cerró: lo último que dijo por stderr es la pista.
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let said: Vec<String> = stderr
                        .as_ref()
                        .map(|rx| {
                            std::iter::from_fn(|| rx.recv_timeout(Duration::from_millis(200)).ok())
                                .take(200)
                                .collect()
                        })
                        .unwrap_or_default();
                    let tail = said[said.len().saturating_sub(3)..].join("\n");
                    return Err(if tail.trim().is_empty() {
                        "El servidor se cerró".to_owned()
                    } else {
                        tail
                    });
                }
            };
            let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            if msg["id"] == 1 {
                if let Some(error) = failure(&msg) {
                    return Err(error);
                }
                send(initialized());
                send(list_message());
            } else if msg["id"] == 2 {
                return listed(&msg);
            }
        }
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

/// El siguiente evento de un flujo SSE: (nombre, datos).
fn next_event(reader: &mut impl BufRead) -> Result<(String, String), String> {
    let (mut event, mut data) = (String::new(), Vec::new());
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err(NO_REPLY.to_owned());
        }
        let line = line.trim_end_matches(['\n', '\r']);
        if line.is_empty() {
            if event.is_empty() && data.is_empty() {
                continue;
            }
            if event.is_empty() {
                event = "message".to_owned();
            }
            return Ok((event, data.join("\n")));
        }
        if let Some(v) = line.strip_prefix("event:") {
            event = v.trim().to_owned();
        } else if let Some(v) = line.strip_prefix("data:") {
            data.push(v.trim().to_owned());
        }
    }
}

/// El mensaje con `id` entre los eventos de un flujo.
fn rpc_in(reader: &mut impl BufRead, id: u64) -> Result<Value, String> {
    loop {
        let (event, data) = next_event(reader)?;
        if event != "message" {
            continue;
        }
        if let Ok(msg) = serde_json::from_str::<Value>(&data)
            && msg["id"] == id
        {
            return Ok(msg);
        }
    }
}

fn header<'a>(res: &'a Response<Body>, name: &str) -> &'a str {
    res.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

fn rpc_from(res: Response<Body>, id: u64) -> Result<Value, String> {
    if header(&res, "content-type").contains("text/event-stream") {
        return rpc_in(&mut BufReader::new(res.into_body().into_reader()), id);
    }
    serde_json::from_reader(res.into_body().into_reader()).map_err(|e| e.to_string())
}

fn http_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => TIMED_OUT.to_owned(),
        other => other.to_string(),
    }
}

/// Un 401/403 corta la prueba: OAuth si el servidor lo anuncia; si no, una cabecera que falta o está mal.
fn check(res: &Response<Body>, spec: &Spec) -> Result<(), String> {
    let status = res.status().as_u16();
    if status == 401 || status == 403 {
        let challenge = header(res, "www-authenticate").to_lowercase();
        let has_auth = spec
            .headers
            .keys()
            .any(|k| k.eq_ignore_ascii_case("authorization"));
        let oauth = status == 401
            && (challenge.contains("resource_metadata")
                || (challenge.trim_start().starts_with("bearer") && !has_auth));
        return Err(if oauth {
            format!(
                "El servidor pide iniciar sesión (OAuth, HTTP {status}): autorízalo desde el agente; Tutti no puede probarlo sin esa sesión"
            )
        } else {
            format!(
                "El servidor pide autenticación (HTTP {status}): revisa las cabeceras o autoriza desde el agente"
            )
        });
    }
    if !res.status().is_success() {
        return Err(format!("El servidor respondió HTTP {status}"));
    }
    Ok(())
}

fn post(
    client: &Agent,
    url: &str,
    spec: &Spec,
    extra: &[(&str, &str)],
    body: &Value,
) -> Result<Response<Body>, String> {
    let mut request = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");
    for (k, v) in &spec.headers {
        request = request.header(k.as_str(), v.as_str());
    }
    for (k, v) in extra {
        request = request.header(*k, *v);
    }
    request.send(body.to_string()).map_err(http_error)
}

/// La URL del evento `endpoint`, que puede venir relativa.
fn join_url(base: &str, to: &str) -> String {
    if to.starts_with("http://") || to.starts_with("https://") {
        return to.to_owned();
    }
    let after = base.find("://").map_or(0, |i| i + 3);
    let origin = base[after..].find('/').map_or(base.len(), |i| after + i);
    if to.starts_with('/') {
        return format!("{}{to}", &base[..origin]);
    }
    let path = base.split(['?', '#']).next().unwrap_or(base);
    match path.rfind('/').filter(|&i| i >= origin) {
        Some(i) => format!("{}{to}", &path[..=i]),
        None => format!("{path}/{to}"),
    }
}

/// El transporte antiguo: un GET abre el flujo y su evento `endpoint` dice a dónde mandar los mensajes.
fn sse(client: &Agent, spec: &Spec) -> Tools {
    let mut request = client.get(&spec.url).header("Accept", "text/event-stream");
    for (k, v) in &spec.headers {
        request = request.header(k.as_str(), v.as_str());
    }
    let res = request.call().map_err(http_error)?;
    check(&res, spec)?;
    let mut events = BufReader::new(res.into_body().into_reader());
    let endpoint = loop {
        let (event, data) = next_event(&mut events)?;
        if event == "endpoint" {
            break join_url(&spec.url, &data);
        }
    };
    let send = |body: Value| {
        let res = post(client, &endpoint, spec, &[], &body)?;
        check(&res, spec)
    };
    send(init_message())?;
    if let Some(error) = failure(&rpc_in(&mut events, 1)?) {
        return Err(error);
    }
    send(initialized())?;
    send(list_message())?;
    listed(&rpc_in(&mut events, 2)?)
}

fn remote(spec: &Spec) -> Tools {
    let client: Agent = Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    if spec.sse {
        return sse(&client, spec);
    }
    let first = post(&client, &spec.url, spec, &[], &init_message())?;
    // Así rechaza el POST un servidor que solo habla SSE.
    if matches!(first.status().as_u16(), 400 | 404 | 405) {
        return sse(&client, spec);
    }
    check(&first, spec)?;
    let session = header(&first, "mcp-session-id").to_owned();
    let init = rpc_from(first, 1)?;
    if let Some(error) = failure(&init) {
        return Err(error);
    }
    let version = init["result"]["protocolVersion"]
        .as_str()
        .unwrap_or(PROTOCOL)
        .to_owned();
    let mut extra = vec![("mcp-protocol-version", version.as_str())];
    if !session.is_empty() {
        extra.push(("mcp-session-id", session.as_str()));
    }
    post(&client, &spec.url, spec, &extra, &initialized())?;
    let list = post(&client, &spec.url, spec, &extra, &list_message())?;
    check(&list, spec)?;
    listed(&rpc_from(list, 2)?)
}

/// Prueba `spec` con las variables expandidas; los locales arrancan en `cwd`.
pub fn probe(spec: &Spec, cwd: Option<&Path>) -> Probe {
    let started = Instant::now();
    let spec = expand(spec);
    let result = if spec.remote {
        remote(&spec)
    } else {
        local(&spec, cwd, TIMEOUT)
    };
    let ms = started.elapsed().as_millis();
    match result {
        Ok(tools) => Probe {
            ok: true,
            message: format!("Conecta: {} herramientas", tools.len()),
            tools,
            ms,
        },
        Err(message) => Probe {
            ok: false,
            message,
            tools: Vec::new(),
            ms,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_and_urls() {
        let var = |n: &str| (n == "A").then(|| "1".to_owned());
        assert_eq!(expand_vars("${A}-${B:-x}-${C}-${ no}", &var), "1-x--${ no}");
        assert_eq!(join_url("http://h/a/sse?x=1", "msg"), "http://h/a/msg");
        assert_eq!(join_url("http://h/a/sse", "/m?s=1"), "http://h/m?s=1");
        assert_eq!(join_url("http://h", "m"), "http://h/m");
    }

    /// Un servidor MCP de mentira en `sh`: contesta a initialize y a tools/list.
    #[test]
    fn probes_a_local_server() {
        let script = r#"read a; echo '{"jsonrpc":"2.0","id":1,"result":{}}'; read b; read c; printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"uno","description":"d\nmás"}]}}'"#;
        let spec = Spec {
            command: "sh".into(),
            args: vec!["-c".into(), script.to_owned()],
            ..Spec::default()
        };
        let p = probe(&spec, None);
        assert!(p.ok, "{}", p.message);
        assert_eq!(
            (p.tools[0].name.as_str(), p.tools[0].description.as_str()),
            ("uno", "d")
        );
        let broken = Spec {
            command: "sh".into(),
            args: vec!["-c".into(), "echo fallo >&2; exit 3".into()],
            ..Spec::default()
        };
        assert_eq!(probe(&broken, None).message, "fallo");
    }
}
