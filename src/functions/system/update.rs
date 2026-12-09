//! Actualizaciones: avisa cuando hay en GitHub una release más nueva. Como AppImage, la descarga,
//! comprueba su hash y la pone en el sitio de la actual; instalada en Windows, descarga el
//! instalador, lo comprueba y lo ejecuta al reiniciar. De cualquier otra forma solo se ofrece abrir
//! la página de la release.
//!
//! La app Electron anterior se actualiza a esta por su cuenta: la release marcada como «latest»
//! lleva los paquetes y los `latest*.yml` que ella lee (`scripts/appimage.sh` y `windows.sh`).
//!
//! Compilada en depuración solo pregunta si se pide a mano. `TUTTI_UPDATE_URL` cambia de dónde se lee la lista de
//! releases (el mismo JSON que da GitHub), para probar.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde_json::Value;

use crate::functions::editor::lsp::Wake;
use crate::functions::{system::bundle, system::changelog};
use crate::i18n::t;

const REPO: &str = "cyansaju-sys/tutti";
const FIRST: Duration = Duration::from_secs(8);
const EVERY: Duration = Duration::from_secs(30 * 60);
const TIMEOUT: Duration = Duration::from_secs(10);

/// El paquete de una release para este sistema.
#[derive(Clone, PartialEq, Debug)]
pub struct Asset {
    pub url: String,
    pub size: u64,
    /// En hexadecimal.
    pub sha256: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Offer {
    pub version: String,
    /// La página de la release.
    pub page: String,
    /// `None`: no se puede instalar sola.
    pub asset: Option<Asset>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub enum State {
    #[default]
    Idle,
    Available(Offer),
    Downloading(u8),
    /// Ya está en su sitio: falta reiniciar.
    Ready,
    Error(String),
}

/// El resultado de una búsqueda pedida a mano.
#[derive(Clone, PartialEq, Debug)]
pub enum Answer {
    UpToDate,
    Found(String),
    /// No se pudo leer la lista de releases.
    Failed,
}

enum Message {
    Checked(Option<Offer>),
    /// Lo que se pidió a mano; `Err` si no hubo respuesta.
    Asked(Result<Option<Offer>, ()>),
    Progress(u8),
    Installed(Result<(), String>),
}

/// Sin `start` no hace nada (las pruebas).
pub struct Updater {
    pub state: State,
    sender: Sender<Message>,
    inbox: Receiver<Message>,
    /// Lo que se está ejecutando, si se puede actualizar solo: el AppImage o, en Windows, la app
    /// instalada.
    target: Option<PathBuf>,
    /// Lo que hay que abrir al reiniciar.
    next: Option<PathBuf>,
    /// Hay una búsqueda a mano en marcha.
    asking: bool,
    answer: Option<Answer>,
}

impl Default for Updater {
    fn default() -> Self {
        let (sender, inbox) = channel();
        Self {
            state: State::Idle,
            sender,
            inbox,
            target: None,
            next: None,
            asking: false,
            answer: None,
        }
    }
}

/// ¿Es el paquete de este sistema?
fn is_package(name: &str) -> bool {
    if cfg!(windows) {
        name.starts_with("Tutti-Setup-") && name.ends_with(".exe")
    } else {
        name.ends_with(".AppImage")
    }
}

/// La más nueva de las releases publicadas, si supera a `current`.
pub fn offered(releases: &Value, current: &str) -> Option<Offer> {
    let version = |tag: &str| changelog::numbers(tag.trim_start_matches('v'));
    let (tag, release) = releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| Some((r["tag_name"].as_str()?, r)))
        .filter(|(tag, _)| version(tag) > changelog::numbers(current))
        .max_by_key(|(tag, _)| version(tag))?;
    let asset = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"].as_str().is_some_and(is_package))
        .and_then(|a| {
            Some(Asset {
                url: a["browser_download_url"].as_str()?.to_owned(),
                size: a["size"].as_u64()?,
                // Sin hash no se instala nada.
                sha256: a["digest"].as_str()?.strip_prefix("sha256:")?.to_owned(),
            })
        });
    Some(Offer {
        version: tag.trim_start_matches('v').to_owned(),
        page: format!("https://github.com/{REPO}/releases/tag/{tag}"),
        asset,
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

/// Sin red no se molesta al usuario. Devuelve `false` si ya no hay quien escuche.
fn check(sender: &Sender<Message>, wake: &Wake) -> bool {
    let Some(releases) = releases() else {
        return true;
    };
    let offer = offered(&releases, changelog::VERSION);
    let alive = sender.send(Message::Checked(offer)).is_ok();
    wake();
    alive
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Guarda lo que llega junto a `target` y, si el hash coincide, lo pone en su sitio.
fn replace(
    mut source: impl Read,
    target: &Path,
    asset: &Asset,
    progress: impl Fn(u8),
) -> Result<(), String> {
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(".new");
    let partial = target.with_file_name(name);
    let failed = |e: std::io::Error| e.to_string();
    let written = (|| {
        let mut file = std::fs::File::create(&partial).map_err(failed)?;
        let mut digest = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buffer = vec![0; 64 * 1024];
        let (mut total, mut shown) = (0u64, 0);
        loop {
            let read = source.read(&mut buffer).map_err(failed)?;
            if read == 0 {
                break;
            }
            digest.update(&buffer[..read]);
            file.write_all(&buffer[..read]).map_err(failed)?;
            total += read as u64;
            let percent = (total * 100 / asset.size.max(1)).min(100) as u8;
            if percent != shown {
                shown = percent;
                progress(percent);
            }
        }
        file.sync_all().map_err(failed)?;
        if !hex(digest.finish().as_ref()).eq_ignore_ascii_case(&asset.sha256) {
            return Err(t("m.upd.hash").to_owned());
        }
        // Con los permisos del actual, que ya se puede ejecutar.
        if let Ok(current) = std::fs::metadata(target) {
            std::fs::set_permissions(&partial, current.permissions()).map_err(failed)?;
        }
        std::fs::rename(&partial, target).map_err(failed)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

fn download(asset: &Asset, target: &Path, progress: impl Fn(u8)) -> Result<(), String> {
    let mut response = ureq::get(&asset.url)
        .header("User-Agent", "tutti")
        .config()
        .timeout_connect(Some(TIMEOUT))
        .build()
        .call()
        .map_err(|e| e.to_string())?;
    replace(response.body_mut().as_reader(), target, asset, progress)
}

impl Updater {
    /// Pregunta al poco de arrancar y después cada media hora.
    pub fn start(wake: Wake) -> Self {
        // Solo se publica para x86_64.
        let target = bundle::appimage()
            .or_else(bundle::windows_install)
            .filter(|_| cfg!(target_arch = "x86_64"));
        let updater = Self {
            target,
            ..Self::default()
        };
        if !cfg!(debug_assertions) || std::env::var_os("TUTTI_UPDATE_URL").is_some() {
            let sender = updater.sender.clone();
            std::thread::spawn(move || {
                std::thread::sleep(FIRST);
                while check(&sender, &wake) {
                    std::thread::sleep(EVERY);
                }
            });
        }
        updater
    }

    /// ¿Se puede descargar e instalar sola?
    pub fn can_install(&self) -> bool {
        self.target.is_some()
            && matches!(&self.state, State::Available(offer) if offer.asset.is_some())
    }

    /// Atiende lo que haya llegado. Devuelve `true` si cambió de fase.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(message) = self.inbox.try_recv() {
            let busy = matches!(self.state, State::Downloading(_) | State::Ready);
            let message = match message {
                Message::Asked(result) => {
                    self.asking = false;
                    self.answer = Some(match &result {
                        Ok(Some(offer)) => Answer::Found(offer.version.clone()),
                        Ok(None) => Answer::UpToDate,
                        Err(()) => Answer::Failed,
                    });
                    match result {
                        Ok(offer) => Message::Checked(offer),
                        Err(()) => continue,
                    }
                }
                other => other,
            };
            let next = match message {
                Message::Asked(_) => continue,
                Message::Checked(_) if busy => continue,
                Message::Checked(offer) => offer.map_or(State::Idle, State::Available),
                Message::Progress(percent) => State::Downloading(percent),
                Message::Installed(Ok(())) => State::Ready,
                Message::Installed(Err(e)) => State::Error(e),
            };
            changed |= std::mem::discriminant(&next) != std::mem::discriminant(&self.state);
            self.state = next;
        }
        changed
    }

    /// Pregunta ahora, sin esperar a la siguiente vez; la respuesta se recoge con `take_answer`.
    /// Devuelve `false` si ya está preguntando o instalando.
    pub fn check_now(&mut self, wake: Wake) -> bool {
        if self.asking || matches!(self.state, State::Downloading(_) | State::Ready) {
            return false;
        }
        self.asking = true;
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let result = releases()
                .map(|r| offered(&r, changelog::VERSION))
                .ok_or(());
            let _ = sender.send(Message::Asked(result));
            wake();
        });
        true
    }

    pub fn take_answer(&mut self) -> Option<Answer> {
        self.answer.take()
    }

    /// Descarga la versión ofrecida; no hace nada si no se puede instalar sola.
    pub fn install(&mut self, wake: Wake) {
        let (true, State::Available(offer), Some(target)) =
            (self.can_install(), &self.state, self.target.clone())
        else {
            return;
        };
        let (Some(asset), version) = (offer.asset.clone(), offer.version.clone()) else {
            return;
        };
        // En Windows no se puede pisar lo que se ejecuta: se baja el instalador aparte.
        let target = if cfg!(windows) {
            std::env::temp_dir().join(format!("Tutti-Setup-{version}.exe"))
        } else {
            target
        };
        self.next = Some(target.clone());
        self.state = State::Downloading(0);
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let result = download(&asset, &target, |percent| {
                let _ = sender.send(Message::Progress(percent));
                wake();
            });
            let _ = sender.send(Message::Installed(result));
            wake();
        });
    }

    /// Tras un fallo, vuelve a preguntar.
    pub fn retry(&mut self, wake: Wake) {
        self.state = State::Idle;
        let sender = self.sender.clone();
        std::thread::spawn(move || check(&sender, &wake));
    }

    /// Abre la versión nueva; quien llama debe cerrar esta.
    pub fn relaunch(&self) -> Result<(), String> {
        let next = self.next.as_ref().ok_or_else(String::new)?;
        let mut command = std::process::Command::new(next);
        if cfg!(windows) {
            // El instalador espera a que se cierre esta y abre la nueva.
            command.args(["/S", "--force-run"]);
        }
        command.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/system/update.rs"]
mod tests;
