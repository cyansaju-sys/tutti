//! Los atajos que se pueden cambiar. Una combinación se escribe como en la app anterior
//! («Ctrl+Shift+P») y los cambios van en la clave `keybindings` de `settings.json`.

use std::collections::BTreeMap;
use std::sync::RwLock;

use serde_json::{Map, Value};

use crate::functions::system::storage;

const KEY: &str = "keybindings";

pub struct Command {
    pub id: &'static str,
    /// La de fábrica.
    pub combo: &'static str,
    /// Clave del texto que dice lo que hace.
    pub label: &'static str,
}

const fn command(id: &'static str, combo: &'static str, label: &'static str) -> Command {
    Command { id, combo, label }
}

pub const COMMANDS: [Command; 18] = [
    command("save", "Ctrl+S", "sc.save"),
    command("closeTab", "Ctrl+W", "sc.closeTab"),
    command("quickOpen", "Ctrl+E", "sc.quickOpen"),
    command("quickOpenAlt", "Ctrl+Shift+P", "sc.quickOpen"),
    command("goLine", "Ctrl+G", "sc.goLine"),
    command("toggleEdit", "Ctrl+Shift+L", "sc.toggleEdit"),
    command("openAgent", "Ctrl+Shift+N", "sc.openAgent"),
    command("toggleTerminal", "Ctrl+Shift+T", "sc.toggleTerminal"),
    command("closePanel", "Ctrl+Shift+W", "sc.closePanel"),
    command("toggleSidebar", "Ctrl+Shift+B", "sc.toggleSidebar"),
    command("tab:files", "Ctrl+Shift+E", "tab.files"),
    command("tab:search", "Ctrl+Shift+F", "sc.searchProject"),
    command("replaceProject", "Ctrl+Shift+H", "sc.replaceProject"),
    command("tab:agents", "Ctrl+Shift+A", "sc.agents"),
    command("tab:git", "Ctrl+Shift+G", "sc.git"),
    command("tab:tutti", "Ctrl+Shift+J", "sc.tutti"),
    command("tab:powers", "Ctrl+Shift+X", "tab.powers"),
    command("quit", "Ctrl+Q", "sc.quitApp"),
];

/// Las del editor, el portapapeles y las fijas de la app: no se pueden asignar.
const RESERVED: [&str; 18] = [
    "Ctrl+C",
    "Ctrl+V",
    "Ctrl+Shift+C",
    "Ctrl+Shift+V",
    "Shift+Insert",
    "Ctrl+F",
    "Ctrl+H",
    "Ctrl+L",
    "Ctrl+Space",
    "Ctrl+1",
    "Ctrl+2",
    "Ctrl+3",
    "Ctrl+4",
    "Ctrl+5",
    "Ctrl+6",
    "F1",
    "Ctrl+PageUp",
    "Ctrl+PageDown",
];

pub type Overrides = BTreeMap<String, String>;

pub fn binding<'a>(id: &str, overrides: &'a Overrides) -> &'a str {
    match overrides.get(id) {
        Some(combo) => combo,
        None => COMMANDS.iter().find(|c| c.id == id).map_or("", |c| c.combo),
    }
}

/// Lleva Ctrl o Alt, o es una tecla de función: una letra sola escribiría en el editor.
pub fn assignable(combo: &str) -> bool {
    let function = combo
        .strip_prefix('F')
        .is_some_and(|n| n.parse::<u8>().is_ok());
    function || combo.starts_with("Ctrl+") || combo.starts_with("Alt+")
}

#[derive(PartialEq, Debug)]
pub enum Conflict {
    Reserved,
    /// La usa ya la orden con ese texto.
    Taken(&'static str),
}

pub fn conflict(combo: &str, id: &str, overrides: &Overrides) -> Option<Conflict> {
    if RESERVED.contains(&combo) {
        return Some(Conflict::Reserved);
    }
    COMMANDS
        .iter()
        .find(|c| c.id != id && binding(c.id, overrides) == combo)
        .map(|c| Conflict::Taken(c.label))
}

/// «Ctrl+Shift+P» → «Ctrl + Shift + P», como se muestra.
pub fn shown(combo: &str) -> String {
    combo.split('+').collect::<Vec<_>>().join(" + ")
}

static CURRENT: RwLock<Option<Overrides>> = RwLock::new(None);

fn read() -> Overrides {
    storage::setting(KEY)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, combo)| Some((id, combo.as_str()?.to_owned())))
        .collect()
}

/// Los cambios del usuario. Se leen del disco una sola vez.
pub fn overrides() -> Overrides {
    if let Ok(current) = CURRENT.read()
        && let Some(found) = current.as_ref()
    {
        return found.clone();
    }
    let found = read();
    if let Ok(mut current) = CURRENT.write() {
        *current = Some(found.clone());
    }
    found
}

pub fn current(id: &str) -> String {
    binding(id, &overrides()).to_owned()
}

/// Cambia un atajo; `None` vuelve al de fábrica.
pub fn set(id: &str, combo: Option<&str>) {
    let mut all = overrides();
    let factory = COMMANDS.iter().find(|c| c.id == id).map(|c| c.combo);
    match combo.filter(|c| Some(*c) != factory) {
        Some(combo) => all.insert(id.to_owned(), combo.to_owned()),
        None => all.remove(id),
    };
    let value: Map<String, Value> = all
        .iter()
        .map(|(id, combo)| (id.clone(), combo.clone().into()))
        .collect();
    storage::set_setting(KEY, value.into());
    if let Ok(mut current) = CURRENT.write() {
        *current = Some(all);
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/system/keybindings.rs"]
mod tests;
