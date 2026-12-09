//! El puente con Node (`bridge/`): Rust lanza `node bridge.mjs`, le escribe una petición JSON en una
//! línea y lee su respuesta. Es la vía a los SDK de los agentes; el modo agente usará el mismo.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::functions::{mcp, system::bundle};
use crate::i18n::{t, tv};

const SCRIPT: &str = "bridge.mjs";

/// La carpeta del puente: `TUTTI_BRIDGE_DIR`, junto al ejecutable o, desarrollando, la del código.
pub(crate) fn folder() -> Option<PathBuf> {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("bridge")));
    [
        std::env::var_os("TUTTI_BRIDGE_DIR").map(PathBuf::from),
        beside,
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("bridge")),
    ]
    .into_iter()
    .flatten()
    .find(|dir| dir.join(SCRIPT).is_file())
}

/// El `result` de la respuesta a la petición, o su error.
fn answer(output: &str) -> Option<Result<Value, String>> {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|reply| reply["id"] == 1)
        .map(|reply| match reply["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(reply["result"].clone()),
        })
}

/// Pide algo al puente y espera la respuesta. Tarda: va en otro hilo.
pub fn call(method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
    let dir = folder().ok_or_else(|| t("br.missing").to_owned())?;
    run(&bundle::node(), &dir, method, params, timeout)
}

fn run(
    node: &OsStr,
    dir: &Path,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let failed = |error: String| tv("br.failed", &[("error", &error)]);
    let mut child = crate::functions::system::bundle::quiet(&mut Command::new(node))
        .arg(dir.join(SCRIPT))
        .current_dir(dir)
        .env("PATH", mcp::extended_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => t("br.noNode").to_owned(),
            _ => failed(e.to_string()),
        })?;
    let request = json!({ "id": 1, "method": method, "params": params });
    if let Some(mut stdin) = child.stdin.take() {
        // Al soltarla se cierra la entrada y Node termina tras responder.
        writeln!(stdin, "{request}").map_err(|e| failed(e.to_string()))?;
    }
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(stdout) = &mut stdout {
            let _ = stdout.read_to_string(&mut text);
        }
        text
    });
    let started = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failed(format!("> {} s", timeout.as_secs())));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let output = reader.join().unwrap_or_default();
    answer(&output)
        .unwrap_or_else(|| Err("—".to_owned()))
        .map_err(failed)
}

#[cfg(test)]
#[path = "../../../tests/functions/ai/bridge.rs"]
mod tests;
