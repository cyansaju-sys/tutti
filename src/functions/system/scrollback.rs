//! Lo que las terminales de cada proyecto recuerdan al volver a él: su contenido (con colores) y la
//! carpeta en la que estaban. Va en `terminals/`, dentro de la configuración, y solo lo lee su dueño.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::functions::system::storage;

/// Líneas que se guardan de cada terminal, como mucho.
const MAX_LINES: usize = 1000;

#[derive(Default, PartialEq, Clone, Debug)]
pub struct Saved {
    pub terminals: Vec<Shell>,
    pub active: usize,
    /// El panel estaba a la vista.
    pub open: bool,
}

#[derive(Default, PartialEq, Clone, Debug)]
pub struct Shell {
    pub cwd: Option<PathBuf>,
    /// Texto con secuencias ANSI, listo para volver a escribirlo en un emulador.
    pub history: String,
}

/// El historial y la pantalla como texto con colores, sin las líneas vacías del final. Las líneas
/// partidas por el ancho van seguidas, así se vuelven a partir donde toque.
pub fn capture(screen: &mut vt100::Screen) -> String {
    let (height, cols) = screen.size();
    let scrolled = screen.scrollback();
    screen.set_scrollback(usize::MAX);
    let mut offset = screen.scrollback();
    // (contenido, sigue en la siguiente, está vacía)
    let mut rows: Vec<(String, bool, bool)> = Vec::new();
    loop {
        screen.set_scrollback(offset);
        // El historial se lee por páginas; la última, con `offset` a cero, es la pantalla.
        let page = match offset {
            0 => usize::from(height.get()),
            n => usize::from(height.get()).min(n),
        };
        let plain = screen.rows(0, cols.get());
        let formatted = screen.rows_formatted(0, cols.get());
        for (row, (text, plain)) in formatted.zip(plain).take(page).enumerate() {
            let wrapped = screen.row_wrapped(row as u16);
            rows.push((text, wrapped, plain.trim().is_empty()));
        }
        if offset == 0 {
            break;
        }
        offset -= page;
    }
    screen.set_scrollback(scrolled);

    let used = rows.iter().rposition(|r| !r.2).map_or(0, |at| at + 1);
    let first = used.saturating_sub(MAX_LINES);
    let mut history = String::new();
    let mut joined = true;
    for (text, wrapped, _) in &rows[first..used] {
        if !joined {
            history.push_str("\r\n");
        }
        // Cada fila da por hecho que empieza sin estilo.
        history.push_str("\x1b[m");
        history.push_str(text);
        joined = *wrapped;
    }
    history
}

pub fn parse(text: &str) -> Saved {
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    Saved {
        terminals: value["terminals"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|t| Shell {
                        cwd: t["cwd"].as_str().map(PathBuf::from),
                        history: t["history"].as_str().unwrap_or_default().to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        active: value["active"].as_u64().unwrap_or_default() as usize,
        open: value["open"].as_bool().unwrap_or_default(),
    }
}

pub fn text(saved: &Saved) -> String {
    let terminals: Vec<Value> = saved
        .terminals
        .iter()
        .map(|t| json!({ "cwd": t.cwd, "history": t.history }))
        .collect();
    json!({ "terminals": terminals, "active": saved.active, "open": saved.open }).to_string()
}

fn file(project: &Path) -> Option<PathBuf> {
    let digest = ring::digest::digest(
        &ring::digest::SHA256,
        project.as_os_str().as_encoded_bytes(),
    );
    let name: String = digest.as_ref()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Some(
        storage::config_dir()?
            .join("terminals")
            .join(format!("{name}.json")),
    )
}

pub fn load(project: &Path) -> Saved {
    file(project)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

/// Sin terminales se borra lo guardado. Si no se puede escribir, no se recuerda.
pub fn save(project: &Path, saved: &Saved) {
    let Some(file) = file(project) else { return };
    if saved.terminals.is_empty() {
        let _ = std::fs::remove_file(file);
        return;
    }
    let Some(dir) = file.parent() else { return };
    let _ = std::fs::create_dir_all(dir);
    // La salida puede llevar claves: nace ya con permiso solo para su dueño, y se cambia de golpe.
    let draft = file.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&draft)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text(saved).as_bytes()));
    if written.is_ok() {
        let _ = std::fs::rename(draft, file);
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/system/scrollback.rs"]
mod tests;
