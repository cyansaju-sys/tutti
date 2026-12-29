//! El consumo de Claude Code y Codex que da el puente: límites del plan y la sesión en curso.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::functions::{ai::agents, ai::bridge};
use crate::i18n::{t, tv};

/// Más que el máximo que el puente espera a Anthropic.
const TIMEOUT: Duration = Duration::from_secs(45);
const COMMANDS: [&str; 2] = ["claude", "codex"];

#[derive(Debug, PartialEq)]
pub struct Limit {
    pub label: String,
    pub percent: f32,
    /// En milisegundos desde 1970.
    pub resets_at: u64,
}

#[derive(Debug)]
pub struct Usage {
    pub name: String,
    pub command: String,
    pub limits: Vec<Limit>,
    /// Tokens de la ventana de 5 h en curso y cuándo acaba.
    pub window: Option<(u64, u64)>,
    /// Por qué no hay límites; vacío si no hay nada que explicar.
    pub note: String,
    /// El correo de la cuenta con la que se inició sesión; vacío si no se sabe.
    pub email: String,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// El nombre de un límite: Claude da una clave; Codex, cuántos minutos abarca.
fn label(limit: &Value) -> Option<String> {
    if let Some(key) = limit["key"].as_str() {
        let text = match key {
            "five_hour" => "m.us.five",
            "seven_day" => "m.us.seven",
            "seven_day_opus" => "m.us.opus",
            "seven_day_sonnet" => "m.us.sonnet",
            _ => return None,
        };
        return Some(t(text).to_owned());
    }
    let minutes = limit["minutes"].as_u64()?;
    Some(if minutes >= 1440 && minutes % 1440 == 0 {
        tv("m.us.dayWord", &[("n", &(minutes / 1440).to_string())])
    } else if minutes >= 60 {
        format!("{} h", (minutes + 30) / 60)
    } else {
        format!("{minutes} min")
    })
}

fn note(error: &str) -> &'static str {
    match error {
        "login" => t("m.us.login"),
        "none" => t("m.us.noLimits"),
        "offline" => t("m.us.offline"),
        "sdk" => t("br.noSdk"),
        "noSessions" => t("m.us.noCodex"),
        _ => "",
    }
}

fn parse(name: &str, command: &str, data: &Value, now: u64) -> Usage {
    let limits = data["limits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            Some(Limit {
                label: label(l)?,
                percent: l["percent"].as_f64()? as f32,
                resets_at: l["resetsAt"].as_u64()?,
            })
        })
        // Lo que ya se reinició no vale.
        .filter(|l| l.resets_at > now)
        .collect();
    let window = &data["window"];
    Usage {
        name: name.to_owned(),
        command: command.to_owned(),
        limits,
        window: window["tokens"].as_u64().zip(window["end"].as_u64()),
        note: note(data["error"].as_str().unwrap_or_default()).to_owned(),
        email: data["email"].as_str().unwrap_or_default().to_owned(),
    }
}

/// El de los agentes instalados. Tarda: va en otro hilo.
pub fn collect() -> Result<Vec<Usage>, String> {
    let installed: Vec<_> = agents::detect()
        .into_iter()
        .filter(|a| COMMANDS.contains(&a.command.as_str()))
        .collect();
    if installed.is_empty() {
        return Ok(Vec::new());
    }
    let commands: Vec<&str> = installed.iter().map(|a| a.command.as_str()).collect();
    let claude = installed.iter().find(|a| a.command == "claude");
    let codex = installed.iter().find(|a| a.command == "codex");
    let params = json!({
        "agents": commands,
        "claude": claude.map(|a| &a.path),
        "codex": codex.map(|a| &a.path),
    });
    let result = bridge::call("usage", params, TIMEOUT)?;
    let now = now_ms();
    Ok(installed
        .iter()
        .map(|a| parse(&a.name, &a.command, &result[a.command.as_str()], now))
        .collect())
}

/// «850», «12.3 k», «1.2 M».
pub fn tokens(n: u64) -> String {
    match n {
        1_000_000.. => format!("{:.1} M", n as f64 / 1_000_000.0),
        1_000.. => format!("{:.1} k", n as f64 / 1_000.0),
        _ => n.to_string(),
    }
}

/// Duración corta: «5 min», «2 h 05 min», «3 d».
pub fn delta(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes >= 24 * 60 {
        format!("{} d", minutes / (24 * 60))
    } else if minutes >= 60 {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    } else {
        format!("{minutes} min")
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/ai/usage.rs"]
mod tests;
