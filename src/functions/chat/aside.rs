//! «/btw»: preguntas al margen. Claude contesta con lo que ya sabe de la conversación, sobre una
//! copia que no se guarda; puede hacerse mientras otra respuesta sigue en curso.

use serde_json::{Value, json};

use super::{Agent, Chat, Waiting, executable};
use crate::i18n::tv;

/// Una pregunta al margen y su respuesta, que no forman parte de la conversación.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Aside {
    pub id: u64,
    pub question: String,
    pub answer: String,
    pub done: bool,
    pub error: Option<String>,
}

/// La pregunta de un «/btw …», si el texto es eso. Vacía: solo se quiere abrir el panel.
pub fn question(text: &str) -> Option<&str> {
    let text = text.trim();
    let (head, rest) = text.split_at_checked(4)?;
    let alone = rest.is_empty() || rest.starts_with(char::is_whitespace);
    (head.eq_ignore_ascii_case("/btw") && alone).then(|| rest.trim())
}

impl Chat {
    /// Pregunta al margen. Va de una en una: la nueva corta la que seguía respondiendo.
    pub fn ask_aside(&mut self, question: &str) {
        let question = question.trim();
        let Some(project) = self.project.clone() else {
            return;
        };
        if question.is_empty() || self.conversation.agent != Agent::Claude {
            return;
        }
        self.cancel_aside();
        self.last_run += 1;
        let id = self.last_run;
        self.asides.push(Aside {
            id,
            question: question.to_owned(),
            ..Aside::default()
        });
        let params = json!({
            "btw": id,
            "question": question,
            "project": project,
            "session": self.conversation.session,
            "model": self.model().map(|m| m.value.clone()),
            "executable": executable(Agent::Claude),
        });
        match self.request("chatBtw", params) {
            Ok(request) => {
                self.pending.insert(request, Waiting::Aside(id));
            }
            Err(e) => self.fail_aside(id, e),
        }
    }

    /// Corta la pregunta al margen que siga respondiendo.
    pub(super) fn cancel_aside(&mut self) {
        let Some(aside) = self.asides.iter_mut().find(|a| !a.done) else {
            return;
        };
        aside.done = true;
        let id = aside.id;
        if let Some(client) = &mut self.client {
            client.request("chatBtwCancel", json!({ "btw": id }));
        }
    }

    /// Borra el hilo.
    pub fn clear_asides(&mut self) {
        self.cancel_aside();
        self.asides.clear();
    }

    fn aside_mut(&mut self, id: u64) -> Option<&mut Aside> {
        self.tabs
            .iter_mut()
            .flat_map(|t| t.asides.iter_mut())
            .find(|a| a.id == id)
    }

    pub(super) fn fail_aside(&mut self, id: u64, error: String) {
        if let Some(aside) = self.aside_mut(id) {
            aside.error = Some(error);
            aside.done = true;
        }
    }

    /// Un trozo de respuesta, su error o su final.
    pub(super) fn aside_event(&mut self, event: &Value) {
        let Some(aside) = event["btw"].as_u64().and_then(|id| self.aside_mut(id)) else {
            return;
        };
        aside.answer += event["text"].as_str().unwrap_or_default();
        if let Some(error) = event["error"].as_str() {
            aside.error = Some(tv("br.failed", &[("error", error)]));
        }
        aside.done |= event["done"].as_bool().unwrap_or(false);
    }

    /// El puente murió: lo que se esperaba ya no llega.
    pub(super) fn drop_asides(&mut self, error: &str) {
        let asides = self.tabs.iter_mut().flat_map(|t| t.asides.iter_mut());
        for aside in asides.filter(|a| !a.done) {
            aside.error = Some(error.to_owned());
            aside.done = true;
        }
    }
}
