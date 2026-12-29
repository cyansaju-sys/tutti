//! Cómo se reparten los modelos de Tutti Code en el selector: los usados hace poco y, después, los
//! de cada proveedor.

use super::Model;

/// Cuántos se recuerdan.
const RECENT: usize = 3;

/// El nombre de un proveedor a partir de su identificador («github-copilot» → «GitHub Copilot»).
pub fn provider_name(id: &str) -> String {
    let special = |word: &str| match word {
        "openai" => Some("OpenAI"),
        "opencode" => Some("OpenCode"),
        "openrouter" => Some("OpenRouter"),
        "github" => Some("GitHub"),
        "xai" => Some("xAI"),
        _ => None,
    };
    let words: Vec<String> = id
        .split('-')
        .map(|word| {
            special(word).map_or_else(
                || {
                    let mut letters = word.chars();
                    let first = letters.next().map(|c| c.to_uppercase().to_string());
                    first.unwrap_or_default() + letters.as_str()
                },
                str::to_owned,
            )
        })
        .collect();
    words.join(" ")
}

/// Las filas del selector: (¿es de «Recientes»?, posición del modelo). Los recientes salen también
/// bajo su proveedor; de `models` se respeta el orden, con los de cada proveedor juntos.
pub fn rows(models: &[Model], recent: &[String]) -> Vec<(bool, usize)> {
    recent
        .iter()
        .filter_map(|value| models.iter().position(|m| m.value == *value))
        .map(|at| (true, at))
        .chain((0..models.len()).map(|at| (false, at)))
        .collect()
}

/// Los recientes después de elegir `chosen` cuando estaba puesto `before`.
pub fn remember(recent: &[String], before: &str, chosen: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for value in [chosen, before]
        .into_iter()
        .chain(recent.iter().map(String::as_str))
    {
        if !value.is_empty() && !list.iter().any(|v| v == value) {
            list.push(value.to_owned());
        }
    }
    list.truncate(RECENT);
    list
}

#[cfg(test)]
#[path = "../../../tests/functions/chat/models.rs"]
mod tests;
