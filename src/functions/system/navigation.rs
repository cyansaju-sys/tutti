//! Por qué proyectos se ha pasado, para volver atrás y adelante como en un navegador.

use std::path::{Path, PathBuf};

/// Cuántos se recuerdan hacia atrás.
const LIMIT: usize = 50;

#[derive(Default)]
pub struct History {
    back: Vec<PathBuf>,
    current: Option<PathBuf>,
    forward: Vec<PathBuf>,
}

impl History {
    /// El proyecto abierto. Ir a otro olvida lo que quedaba hacia delante.
    pub fn visit(&mut self, project: &Path) {
        if self.current.as_deref() == Some(project) {
            return;
        }
        if let Some(previous) = self.current.replace(project.to_path_buf()) {
            self.back.push(previous);
            if self.back.len() > LIMIT {
                self.back.remove(0);
            }
        }
        self.forward.clear();
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// El anterior que todavía exista.
    pub fn go_back(&mut self, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
        step(&mut self.back, &mut self.current, &mut self.forward, exists)
    }

    pub fn go_forward(&mut self, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
        step(&mut self.forward, &mut self.current, &mut self.back, exists)
    }
}

fn step(
    from: &mut Vec<PathBuf>,
    current: &mut Option<PathBuf>,
    to: &mut Vec<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    while let Some(project) = from.pop() {
        if exists(&project) {
            to.extend(current.replace(project.clone()));
            return Some(project);
        }
    }
    None
}

#[cfg(test)]
#[path = "../../../tests/functions/system/navigation.rs"]
mod tests;
