//! El puente en marcha: un Node que sigue vivo, al que se le escribe una petición por línea y del que
//! llegan respuestas y eventos. Escribir y leer van en sus hilos.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::functions::editor::lsp::Wake;
use crate::functions::{ai::bridge, mcp, system::bundle};
use crate::i18n::{t, tv};

/// Lo que se espera a que el puente se cierre solo.
const GRACE: Duration = Duration::from_millis(500);

pub struct Client {
    child: Option<Child>,
    outbox: Sender<Value>,
    /// `None` cuando el puente se cierra.
    inbox: Receiver<Option<Value>>,
    next: u64,
}

impl Drop for Client {
    fn drop(&mut self) {
        // Al cerrarse su entrada el puente corta las respuestas (y los procesos del agente).
        self.outbox = channel().0;
        if let Some(child) = &mut self.child {
            let started = Instant::now();
            while matches!(child.try_wait(), Ok(None)) && started.elapsed() < GRACE {
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Client {
    pub fn start(wake: Wake) -> Result<Self, String> {
        Self::start_script("bridge.mjs", &[], wake)
    }

    /// Lo mismo con otro script de `bridge/` y variables de entorno propias (el dictado).
    pub fn start_script(
        script: &str,
        env: &[(&str, &std::ffi::OsStr)],
        wake: Wake,
    ) -> Result<Self, String> {
        let dir = bridge::folder().ok_or_else(|| t("br.missing").to_owned())?;
        let failed = |e: std::io::Error| tv("br.failed", &[("error", &e.to_string())]);
        let mut child = crate::functions::system::bundle::quiet(&mut Command::new(bundle::node()))
            .arg(dir.join(script))
            .current_dir(&dir)
            .envs(env.iter().copied())
            .env("PATH", mcp::extended_path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => t("br.noNode").to_owned(),
                _ => failed(e),
            })?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err(t("br.missing").to_owned());
        };
        let (outbox, messages) = channel::<Value>();
        std::thread::spawn(move || {
            for message in messages {
                if writeln!(input, "{message}")
                    .and_then(|()| input.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        let (received, inbox) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                let Ok(message) = serde_json::from_str(&line) else {
                    continue;
                };
                if received.send(Some(message)).is_err() {
                    return;
                }
                wake();
            }
            let _ = received.send(None);
            wake();
        });
        Ok(Self {
            child: Some(child),
            outbox,
            inbox,
            next: 0,
        })
    }

    /// Sin proceso, para las pruebas: lo enviado se lee del primer canal.
    #[cfg(test)]
    pub fn fake() -> (Self, Receiver<Value>, Sender<Option<Value>>) {
        let (outbox, sent) = channel();
        let (answers, inbox) = channel();
        let client = Self {
            child: None,
            outbox,
            inbox,
            next: 0,
        };
        (client, sent, answers)
    }

    /// Devuelve el número de la petición, que llevará su respuesta.
    pub fn request(&mut self, method: &str, params: Value) -> u64 {
        self.next += 1;
        let _ = self
            .outbox
            .send(json!({ "id": self.next, "method": method, "params": params }));
        self.next
    }

    pub fn receive(&self) -> Option<Option<Value>> {
        self.inbox.try_recv().ok()
    }
}
