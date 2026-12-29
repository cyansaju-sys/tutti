//! El nombre de la ventana, el que enseñan la barra de tareas y el dock: «lo abierto - proyecto»,
//! como en VS Code.

use std::path::Path;

/// Lo que se ve de un nombre largo antes de recortarlo.
const LONGEST: usize = 60;

/// `item` es la conversación o el archivo de delante, si hay.
pub fn window_title(item: Option<&str>, project: Option<&Path>) -> String {
    let project = project
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy());
    let item = item.filter(|i| !i.is_empty()).map(|text| {
        if text.chars().count() <= LONGEST {
            return text.to_owned();
        }
        let cut: String = text.chars().take(LONGEST).collect();
        format!("{}…", cut.trim_end())
    });
    match (item, project) {
        (Some(item), Some(project)) => format!("{item} - {project}"),
        (Some(item), None) => format!("{item} - Tutti"),
        (None, Some(project)) => format!("Tutti - {project}"),
        (None, None) => "Tutti".to_owned(),
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/system/window_title.rs"]
mod tests;
