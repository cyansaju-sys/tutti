//! Si ya hay otra ventana de Tutti abierta: la primera en arrancar guarda un bloqueo en la carpeta de
//! configuración mientras viva; las demás lo ven ocupado y se abren vacías, sin repetir el proyecto.

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::sync::OnceLock;

use super::storage;

/// El bloqueo de esta ventana, que se suelta solo al cerrarse el proceso.
static HELD: OnceLock<Option<File>> = OnceLock::new();

/// Toma el bloqueo del archivo `lock`; `false` si otro proceso ya lo tiene.
fn take(lock: &Path) -> Option<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// ¿Hay ya otra ventana abierta? Se decide una sola vez por proceso. Si no se puede saber, no.
pub fn another_running() -> bool {
    if cfg!(test) {
        return false;
    }
    let Some(dir) = storage::config_dir() else {
        return false;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    if HELD.get().is_some() {
        return false;
    }
    let held = take(&dir.join("instance.lock"));
    let mine = held.is_some();
    let _ = HELD.set(held);
    !mine
}

#[cfg(test)]
#[path = "../../../tests/functions/system/instance.rs"]
mod tests;
