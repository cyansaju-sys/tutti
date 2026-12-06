//! Dónde está la app cuando va empaquetada como AppImage, con su propio Node.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

const NODE: &str = if cfg!(windows) { "node.exe" } else { "node" };

/// En Windows, que un proceso de fondo no abra una ventana de consola.
pub fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// La carpeta instalada en Windows: la que tiene el desinstalador junto al ejecutable.
pub fn windows_install() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let installed = cfg!(windows) && exe.parent()?.join("Uninstall.exe").is_file();
    installed.then_some(exe)
}

/// El AppImage que se está ejecutando. `APPIMAGE` se hereda (una terminal de la app, por ejemplo),
/// así que solo vale si este ejecutable está dentro de su montaje.
pub fn appimage() -> Option<PathBuf> {
    let inside = std::env::current_exe()
        .ok()?
        .starts_with(std::env::var_os("APPDIR")?);
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| inside && p.is_file())
}

/// Con qué volver a abrir la app: el AppImage (su montaje desaparece al cerrarse) o el ejecutable.
pub fn executable() -> std::io::Result<PathBuf> {
    appimage().map_or_else(std::env::current_exe, Ok)
}

/// El Node que viene junto al ejecutable o, si no hay, el del sistema.
pub fn node() -> OsString {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(NODE)))
        .filter(|node| node.is_file())
        .map_or_else(|| "node".into(), PathBuf::into_os_string)
}
