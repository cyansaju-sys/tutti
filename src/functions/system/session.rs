//! Lo que cada proyecto recuerda al volver a él: los archivos abiertos y cuál estaba delante.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::functions::system::storage;

#[derive(Default, PartialEq, Clone, Debug)]
pub struct Session {
    pub files: Vec<PathBuf>,
    pub active: Option<PathBuf>,
}

fn key(project: &Path) -> String {
    format!("tutti.openFiles.{}", project.display())
}

pub fn parse(text: &str) -> Session {
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    let path = |v: &Value| v.as_str().map(PathBuf::from);
    Session {
        files: value["files"]
            .as_array()
            .map(|list| list.iter().filter_map(path).collect())
            .unwrap_or_default(),
        active: path(&value["active"]),
    }
}

pub fn text(session: &Session) -> String {
    json!({ "files": session.files, "active": session.active }).to_string()
}

pub fn load(project: &Path) -> Session {
    storage::get(&key(project))
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn save(project: &Path, session: &Session) {
    storage::set(&key(project), &text(session));
}

#[cfg(test)]
#[path = "../../../tests/functions/system/session.rs"]
mod tests;
