//! El historial de la caja del chat, como en una terminal: ↑ trae lo que se envió antes, ↓ vuelve
//! hacia lo último y, al pasar el final, devuelve lo que se estaba escribiendo.

/// Por dónde va quien recorre el historial.
#[derive(Default, Debug)]
pub struct Recall {
    /// Cuántos mensajes atrás (0 = el último enviado); `None` si no se está recorriendo.
    at: Option<usize>,
    /// Lo que había escrito antes de empezar, para devolverlo al volver.
    stash: String,
    /// Lo último que se puso en la caja: si cambia, ya se está editando otra cosa.
    shown: String,
}

/// Lo enviado por el usuario, del más antiguo al último y sin repetir seguidos.
pub fn sent<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in texts.map(str::trim).filter(|t| !t.is_empty()) {
        if out.last().is_none_or(|last| last != text) {
            out.push(text.to_owned());
        }
    }
    out
}

impl Recall {
    pub fn browsing(&self) -> bool {
        self.at.is_some()
    }

    /// Si lo de la caja ya no es lo que se trajo, se dejó de recorrer: se escribe algo nuevo.
    pub fn typed(&mut self, input: &str) {
        if self.at.is_some() && input != self.shown {
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.at = None;
        self.stash.clear();
        self.shown.clear();
    }

    /// ↑: el mensaje anterior. `None` si no hay más atrás.
    pub fn older(&mut self, input: &str, history: &[String]) -> Option<String> {
        let next = match self.at {
            None => 0,
            Some(at) => at + 1,
        };
        let text = history.iter().rev().nth(next)?.clone();
        if self.at.is_none() {
            self.stash = input.to_owned();
        }
        self.at = Some(next);
        self.shown.clone_from(&text);
        Some(text)
    }

    /// ↓: el siguiente; pasado el último, lo que se estaba escribiendo.
    pub fn newer(&mut self, history: &[String]) -> Option<String> {
        let at = self.at?;
        let text = match at.checked_sub(1) {
            Some(prev) => {
                self.at = Some(prev);
                history.iter().rev().nth(prev)?.clone()
            }
            None => {
                let stash = std::mem::take(&mut self.stash);
                self.reset();
                return Some(stash);
            }
        };
        self.shown.clone_from(&text);
        Some(text)
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/recall.rs"]
mod tests;
