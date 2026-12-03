//! Lo que el escritorio dice sobre el aspecto (portal de Linux): modo claro u oscuro y color de
//! acento.

use std::process::Command;

fn portal(name: &str) -> Option<String> {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--timeout",
            "1",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            name,
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Si el sistema pide tema claro; `None` si no lo dice.
pub fn system_light() -> Option<bool> {
    parse_scheme(&portal("color-scheme")?)
}

/// El color de acento del sistema.
pub fn system_accent() -> Option<[u8; 3]> {
    parse_accent(&portal("accent-color")?)
}

/// «(<<uint32 1>>,)»: 1 es oscuro, 2 claro y 0 sin preferencia.
fn parse_scheme(reply: &str) -> Option<bool> {
    let value = reply.split("uint32").nth(1)?.trim_start().chars().next()?;
    match value {
        '1' => Some(false),
        '2' => Some(true),
        _ => None,
    }
}

/// «(<<(0.48, 0.78, 0.87)>>,)»: tres valores de 0 a 1.
fn parse_accent(reply: &str) -> Option<[u8; 3]> {
    let numbers: Vec<f64> = reply
        .split(|c: char| !(c.is_ascii_digit() || ".-e".contains(c)))
        .filter_map(|n| n.parse().ok())
        .collect();
    let [r, g, b] = numbers[..] else {
        return None;
    };
    [r, g, b]
        .iter()
        .all(|v| (0.0..=1.0).contains(v))
        .then(|| [r, g, b].map(|v| (v * 255.0).round() as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_portal_replies() {
        assert_eq!(parse_scheme("(<<uint32 1>>,)\n"), Some(false));
        assert_eq!(parse_scheme("(<<uint32 2>>,)\n"), Some(true));
        assert_eq!(parse_scheme("(<<uint32 0>>,)\n"), None);
        assert_eq!(
            parse_accent("(<<(0.0, 0.5, 1.0)>>,)\n"),
            Some([0, 128, 255])
        );
        // Sin color, el portal contesta valores fuera de rango.
        assert_eq!(parse_accent("(<<(-1.0, -1.0, -1.0)>>,)\n"), None);
    }
}
