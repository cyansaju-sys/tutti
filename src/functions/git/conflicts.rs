//! Conflictos de fusión dentro de un archivo.

#[derive(Debug, PartialEq)]
pub struct Conflict {
    /// Líneas (desde 0) de `<<<<<<<`, `=======` y `>>>>>>>`.
    pub start: usize,
    pub middle: usize,
    pub end: usize,
    current: Vec<String>,
    incoming: Vec<String>,
    pub current_label: String,
    pub incoming_label: String,
}

#[derive(Clone, Copy)]
pub enum Choice {
    Current,
    Incoming,
    Both,
}

fn marker<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(mark)?;
    (rest.is_empty() || rest.starts_with(' ')).then(|| rest.trim())
}

pub fn find(text: &str) -> Vec<Conflict> {
    let mut out = Vec::new();
    if !text.contains("<<<<<<<") {
        return out;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut i = 0;
    while i < lines.len() {
        let Some(label) = marker(lines[i].trim_end_matches('\r'), "<<<<<<<") else {
            i += 1;
            continue;
        };
        let mut c = Conflict {
            start: i,
            middle: 0,
            end: 0,
            current: Vec::new(),
            incoming: Vec::new(),
            current_label: label.to_owned(),
            incoming_label: String::new(),
        };
        // 0: la actual · 1: la del ancestro (se ignora) · 2: la entrante
        let mut part = 0;
        for (j, line) in lines.iter().enumerate().skip(i + 1) {
            let clean = line.trim_end_matches('\r');
            if marker(clean, "|||||||").is_some() {
                part = 1;
            } else if clean == "=======" {
                part = 2;
                c.middle = j;
            } else if let Some(label) = marker(clean, ">>>>>>>") {
                c.end = j;
                c.incoming_label = label.to_owned();
                break;
            } else if part == 0 {
                c.current.push((*line).to_owned());
            } else if part == 2 {
                c.incoming.push((*line).to_owned());
            }
        }
        if c.end == 0 || c.middle == 0 {
            break;
        }
        i = c.end + 1;
        out.push(c);
    }
    out
}

/// El texto con ese conflicto resuelto como se elija.
pub fn resolve(text: &str, conflict: &Conflict, choice: Choice) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if conflict.end >= lines.len() {
        return text.to_owned();
    }
    let keep: Vec<&str> = match choice {
        Choice::Current => conflict.current.iter().collect::<Vec<_>>(),
        Choice::Incoming => conflict.incoming.iter().collect(),
        Choice::Both => conflict.current.iter().chain(&conflict.incoming).collect(),
    }
    .into_iter()
    .map(String::as_str)
    .collect();
    lines.splice(conflict.start..=conflict.end, keep);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_resolves() {
        let text = "a\n<<<<<<< HEAD\nmío\n||||||| base\nviejo\n=======\nsuyo\n>>>>>>> rama\nz";
        let found = find(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].incoming_label, "rama");
        assert_eq!(resolve(text, &found[0], Choice::Current), "a\nmío\nz");
        assert_eq!(resolve(text, &found[0], Choice::Both), "a\nmío\nsuyo\nz");
        assert!(find("<<<<<<< sin cierre\n").is_empty());
    }
}
