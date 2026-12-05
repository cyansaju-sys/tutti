//! Actualizaciones: avisa cuando hay en GitHub una release más nueva, para abrir su página. No
//! descarga ni instala nada.
//!
//! Las releases de esta app no llevan AppImage ni `latest*.yml`, que es lo que instala sola la app
//! Electron, y se publican sin marcarlas como «latest», que es lo único que ella mira. Por eso aquí
//! se lee la lista entera.
//!
//! Compilada en depuración no pregunta nada. `TUTTI_UPDATE_URL` cambia de dónde se lee la lista (el
//! mismo JSON que da GitHub), para probar.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::Value;

use super::changelog;
use super::lsp::Wake;

const REPO: &str = "cyansaju-sys/tutti";
const FIRST: Duration = Duration::from_secs(8);
const EVERY: Duration = Duration::from_secs(30 * 60);
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, PartialEq, Debug)]
pub struct Offer {
    pub version: String,
    /// La página de la release.
    pub page: String,
}

/// Sin `start` no hace nada (las pruebas).
#[derive(Default)]
pub struct Updater {
    pub offer: Option<Offer>,
    inbox: Option<Receiver<Option<Offer>>>,
}

/// La más nueva de las releases publicadas, si supera a `current`.
pub fn offered(releases: &Value, current: &str) -> Option<Offer> {
    releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| r["tag_name"].as_str())
        .map(|tag| (changelog::numbers(tag.trim_start_matches('v')), tag))
        .filter(|(numbers, _)| *numbers > changelog::numbers(current))
        .max()
        .map(|(_, tag)| Offer {
            version: tag.trim_start_matches('v').to_owned(),
            page: format!("https://github.com/{REPO}/releases/tag/{tag}"),
        })
}

fn releases() -> Option<Value> {
    let url = std::env::var("TUTTI_UPDATE_URL")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| format!("https://api.github.com/repos/{REPO}/releases?per_page=30"));
    let mut response = ureq::get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "tutti")
        .config()
        .timeout_global(Some(TIMEOUT))
        .build()
        .call()
        .ok()?;
    serde_json::from_str(&response.body_mut().read_to_string().ok()?).ok()
}

impl Updater {
    /// Pregunta al poco de arrancar y después cada media hora.
    pub fn start(wake: Wake) -> Self {
        if cfg!(debug_assertions) && std::env::var_os("TUTTI_UPDATE_URL").is_none() {
            return Self::default();
        }
        let (sender, inbox) = channel();
        std::thread::spawn(move || {
            std::thread::sleep(FIRST);
            loop {
                // Sin red no se molesta al usuario.
                if let Some(releases) = releases() {
                    if sender.send(offered(&releases, changelog::VERSION)).is_err() {
                        break;
                    }
                    wake();
                }
                std::thread::sleep(EVERY);
            }
        });
        Self {
            offer: None,
            inbox: Some(inbox),
        }
    }

    /// Atiende lo que haya llegado.
    pub fn poll(&mut self) {
        while let Some(offer) = self.inbox.as_ref().and_then(|i| i.try_recv().ok()) {
            self.offer = offer;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/functions/update.rs"]
mod tests;
