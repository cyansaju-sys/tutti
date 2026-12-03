//! Iconos de archivos y carpetas del juego «Catppuccin Icons» (MIT; ver assets/icons/NOTICE.md), en sus cuatro paletas.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use eframe::egui::{ImageSource, load::Bytes};
use include_dir::{Dir, include_dir};

use crate::ui::theme;

/// Las paletas que se pueden elegir: (id guardado, carpeta). Su nombre es `icons.{id}`.
pub const FLAVORS: [(&str, &str); 5] = [
    ("auto", "mocha"),
    ("latte", "latte"),
    ("frappe", "frappe"),
    ("macchiato", "macchiato"),
    ("mocha", "mocha"),
];

static LATTE: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/icons/latte");
static FRAPPE: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/icons/frappe");
static MACCHIATO: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/icons/macchiato");
static MOCHA: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/icons/mocha");

/// La paleta que se está pintando (posición en `FLAVORS`).
static FLAVOR: AtomicUsize = AtomicUsize::new(0);

pub fn flavor() -> usize {
    FLAVOR.load(Ordering::Relaxed)
}

pub fn set_flavor(index: usize) {
    FLAVOR.store(index.min(FLAVORS.len() - 1), Ordering::Relaxed);
}

pub fn flavor_index(id: &str) -> usize {
    FLAVORS.iter().position(|f| f.0 == id).unwrap_or(0)
}
const THEME: &str = include_str!("../../assets/icons/theme.json");

/// Carpetas y archivos propios de Tutti y de los agentes, que el tema no asigna.
const OWN_FOLDERS: [(&str, &str); 11] = [
    (".tutti", "folder_core"),
    (".agents", "folder_agents"),
    ("agents", "folder_agents"),
    ("powers", "folder_plugins"),
    ("skills", "folder_scripts"),
    ("hooks", "folder_hooks"),
    ("specs", "folder_tests"),
    ("docs", "folder_docs"),
    ("steering", "folder_templates"),
    ("mcp", "folder_connection"),
    ("roadmap", "folder_routes"),
];
const OWN_FILES: [(&str, &str); 3] = [
    ("agents.md", "robots"),
    ("claude.md", "robots"),
    ("roadmap.md", "todo"),
];

struct Theme {
    file: String,
    folder: String,
    root: String,
    file_names: HashMap<String, String>,
    file_extensions: HashMap<String, String>,
    folder_names: HashMap<String, String>,
}

fn map(value: &serde_json::Value, key: &str) -> HashMap<String, String> {
    value[key]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

fn theme() -> &'static Theme {
    static THEME_CELL: OnceLock<Theme> = OnceLock::new();
    THEME_CELL.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(THEME).unwrap_or_default();
        let text = |k: &str, d: &str| v[k].as_str().unwrap_or(d).to_owned();
        let mut t = Theme {
            file: text("file", "_file"),
            folder: text("folder", "_folder"),
            root: text("root", "_root"),
            file_names: map(&v, "fileNames"),
            file_extensions: map(&v, "fileExtensions"),
            folder_names: map(&v, "folderNames"),
        };
        for (k, icon) in OWN_FOLDERS {
            t.folder_names.insert(k.into(), icon.into());
        }
        for (k, icon) in OWN_FILES {
            t.file_names.insert(k.into(), icon.into());
        }
        t
    })
}

/// Nombre del icono (sin `.svg`) de un archivo o carpeta.
fn icon_name(file_name: &str, dir: bool, root: bool) -> &'static str {
    let t = theme();
    let name = file_name.to_lowercase();
    if dir || root {
        return t
            .folder_names
            .get(&name)
            .map(String::as_str)
            .unwrap_or(if root { &t.root } else { &t.folder });
    }
    if let Some(icon) = t.file_names.get(&name) {
        return icon;
    }
    // Extensiones compuestas primero: «foo.test.ts» -> «test.ts», luego «ts».
    let parts: Vec<&str> = name.split('.').collect();
    for i in 1..parts.len() {
        if let Some(icon) = t.file_extensions.get(&parts[i..].join(".")) {
            return icon;
        }
    }
    &t.file
}

/// Origen de imagen del icono de un archivo o carpeta (`open` = carpeta desplegada).
pub fn source(file_name: &str, dir: bool, open: bool, root: bool) -> Option<ImageSource<'static>> {
    source_in(flavor(), file_name, dir, open, root)
}

/// Lo mismo con una paleta concreta (las muestras del selector).
pub fn source_in(
    flavor: usize,
    file_name: &str,
    dir: bool,
    open: bool,
    root: bool,
) -> Option<ImageSource<'static>> {
    // «auto» sigue al tema: mocha en oscuro y latte en claro.
    let (id, palette) = FLAVORS[flavor.min(FLAVORS.len() - 1)];
    let palette = if id == "auto" && theme::is_light() {
        "latte"
    } else {
        palette
    };
    let icons: &'static Dir<'static> = match palette {
        "latte" => &LATTE,
        "frappe" => &FRAPPE,
        "macchiato" => &MACCHIATO,
        _ => &MOCHA,
    };
    let base = icon_name(file_name, dir, root);
    let file = (open && (dir || root))
        .then(|| icons.get_file(format!("{base}_open.svg")))
        .flatten()
        .or_else(|| icons.get_file(format!("{base}.svg")))?;
    Some(ImageSource::Bytes {
        uri: Cow::Owned(format!("bytes://icons/{palette}/{}", file.path().display())),
        bytes: Bytes::Static(file.contents()),
    })
}
