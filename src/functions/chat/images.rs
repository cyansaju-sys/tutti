//! Las imágenes que se adjuntan a un mensaje: cuáles se admiten y dónde se guarda una pegada.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::functions::system::storage;

/// Las que admite un mensaje.
pub const LIMIT: usize = 5;
const MAX_BYTES: u64 = 5 * 1024 * 1024;
pub const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// Lo que se conserva una pegada: de sobra para que el agente la lea.
const KEEP: Duration = Duration::from_secs(24 * 3600);

/// Añade las que se puedan; `false` si alguna se rechazó.
pub fn attach(attached: &mut Vec<PathBuf>, chosen: impl IntoIterator<Item = PathBuf>) -> bool {
    let mut all = true;
    for path in chosen {
        let image = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e.to_lowercase().as_str()));
        let fits = path.metadata().is_ok_and(|m| m.len() <= MAX_BYTES);
        if image && fits && attached.len() < LIMIT {
            attached.push(path);
        } else {
            all = false;
        }
    }
    all
}

/// Dónde se guardan las pegadas: en la configuración de Tutti, que solo lee su dueño.
pub fn pasted_dir() -> Option<PathBuf> {
    Some(storage::config_dir()?.join("chat-images"))
}

/// Guarda como PNG una imagen del portapapeles (`rgba`, sin premultiplicar) y borra las viejas.
pub fn save_pasted(
    dir: &Path,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
) -> Result<PathBuf, String> {
    let fail = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(dir).map_err(fail)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(fail)?;
    }
    for old in std::fs::read_dir(dir).map_err(fail)?.flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok();
        if age.is_some_and(|at| at.elapsed().is_ok_and(|e| e > KEEP)) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    // Una carpeta por pegada: así la imagen se llama siempre «image.png».
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let folder = dir.join(stamp.to_string());
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let file = folder.join("image.png");
    let (width, height) = (width as u32, height as u32);
    image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "imagen incompleta".to_owned())?
        .save(&file)
        .map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/images.rs"]
mod tests;
