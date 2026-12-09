//! Terminar todo lo que corre dentro de una terminal: matar solo el shell deja vivo lo que lanzó
//! (un servidor de desarrollo, un proceso en segundo plano…).

/// Cuánto se espera a que acaben por las buenas.
#[cfg(unix)]
const GRACE: std::time::Duration = std::time::Duration::from_millis(500);

/// El identificador de sesión de un `/proc/<pid>/stat`.
#[cfg(any(target_os = "linux", test))]
fn session_of(stat: &str) -> Option<u32> {
    // El nombre va entre paréntesis y puede llevar espacios: se cuenta desde el último.
    // Detrás vienen: estado, padre, grupo y sesión.
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(3)?.parse().ok()
}

/// Los procesos de la sesión que abrió `leader` (el shell de una terminal).
#[cfg(target_os = "linux")]
fn members(leader: u32) -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok())
        .filter(|pid| {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .is_ok_and(|stat| session_of(&stat) == Some(leader))
        })
        .collect()
}

/// Sin `/proc`, el grupo del shell.
#[cfg(all(unix, not(target_os = "linux")))]
fn members(leader: u32) -> Vec<i32> {
    i32::try_from(leader)
        .map(|pid| vec![-pid])
        .unwrap_or_default()
}

#[cfg(unix)]
fn signal(pids: &[i32], signal: i32) {
    for &pid in pids {
        // SAFETY: `kill` solo envía una señal; si el proceso ya no está, devuelve un error.
        unsafe { libc::kill(pid, signal) };
    }
}

/// Termina la sesión de `leader`: primero avisa (como al cerrar una terminal) y, a lo que siga vivo,
/// lo mata. No bloquea.
#[cfg(unix)]
pub fn end_session(leader: u32) {
    let running = members(leader);
    if running.is_empty() {
        return;
    }
    signal(&running, libc::SIGHUP);
    signal(&running, libc::SIGTERM);
    std::thread::spawn(move || {
        std::thread::sleep(GRACE);
        signal(&members(leader), libc::SIGKILL);
    });
}

/// En Windows, el árbol de procesos del shell.
#[cfg(windows)]
pub fn end_session(leader: u32) {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &leader.to_string()])
        .creation_flags(NO_WINDOW)
        .status();
}

#[cfg(test)]
#[path = "../../../tests/functions/system/processes.rs"]
mod tests;
