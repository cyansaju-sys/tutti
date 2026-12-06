//! Puente stdio → HTTP para Antigravity: cada línea JSON-RPC que llega por la entrada se envía al
//! servidor de tareas y la respuesta sale por la salida. La app lo es con `--mcp-bridge`.
//! La dirección y la clave llegan por entorno; fuera de Tutti no están y no hay herramientas.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use super::server::{PROTOCOL, server_info};

fn print(message: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", message.trim_end());
    let _ = out.flush();
}

/// Lo que se contesta sin servidor al que reenviar.
fn offline(message: &Value) -> Option<Value> {
    let id = message.get("id").filter(|id| !id.is_null())?;
    let result = match message["method"].as_str()? {
        "initialize" => json!({
            "protocolVersion": message["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": { "tools": {} }, "serverInfo": server_info() }),
        "tools/list" => json!({ "tools": [] }),
        "ping" => json!({}),
        method => {
            return Some(json!({ "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("método desconocido: {method}") } }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn post(url: &str, auth: &str, line: &str) -> Result<String, ureq::Error> {
    let mut response = ureq::post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("Authorization", auth)
        .send(line)?;
    response.body_mut().read_to_string()
}

fn forward(url: &str, auth: &str, line: &str) {
    match post(url, auth, line) {
        Ok(body) if body.trim().is_empty() => {}
        Ok(body) => print(&body),
        Err(e) => {
            let id = serde_json::from_str::<Value>(line)
                .map(|m| m["id"].clone())
                .unwrap_or_default();
            if !id.is_null() {
                let error = json!({ "code": -32000, "message": e.to_string() });
                print(&json!({ "jsonrpc": "2.0", "id": id, "error": error }).to_string());
            }
        }
    }
}

/// Atiende hasta que se cierra la entrada.
pub fn run() {
    let url = std::env::var("TUTTI_MCP_URL")
        .ok()
        .filter(|u| !u.is_empty());
    let auth = std::env::var("TUTTI_MCP_AUTH").unwrap_or_default();
    let mut pending = Vec::new();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match &url {
            // En paralelo: `wait_agent` puede tardar minutos y no debe parar lo demás.
            Some(url) => {
                let (url, auth) = (url.clone(), auth.clone());
                pending.push(std::thread::spawn(move || forward(&url, &auth, &line)));
            }
            None => {
                if let Some(reply) = offline(&message) {
                    print(&reply.to_string());
                }
            }
        }
    }
    for thread in pending {
        let _ = thread.join();
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/bridge.rs"]
mod tests;
