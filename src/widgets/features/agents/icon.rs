//! El icono de un agente: su logo si lo tiene y, si no, su inicial sobre un color propio.

use std::path::Path;

use eframe::egui::{
    self, Align2, Color32, FontId, Image, ImageSource, Rect, Ui, ecolor::Hsva, include_image,
};

use crate::ui::theme::TEXT;

/// Un logo y, si es de un solo color, con cuál se pinta.
struct Logo {
    source: ImageSource<'static>,
    tint: Option<Color32>,
}

fn logo(command: &str) -> Option<Logo> {
    macro_rules! color {
        ($file:literal) => {
            Logo {
                source: include_image!(concat!("../../../../assets/agents/", $file, ".svg")),
                tint: None,
            }
        };
    }
    macro_rules! mono {
        ($file:literal, $tint:expr) => {
            Logo {
                source: include_image!(concat!("../../../../assets/agents/", $file, ".svg")),
                tint: Some($tint),
            }
        };
    }
    Some(match command {
        "claude" => color!("claudecode-color"),
        "opencode" => mono!("opencode", TEXT.get()),
        "agy" => color!("antigravity-color"),
        "codex" => color!("codex-color"),
        "gemini" => color!("geminicli-color"),
        "cursor-agent" => mono!("cursor", TEXT.get()),
        "goose" => mono!("goose", TEXT.get()),
        "amp" => color!("amp-color"),
        "kimi" => color!("kimi-color"),
        "kilo" => mono!("kilocode", TEXT.get()),
        "cline" => mono!("cline", TEXT.get()),
        "qwen" => color!("qwen-color"),
        "copilot" => color!("copilot-color"),
        "vibe" => color!("mistral-color"),
        "kiro-cli" => mono!("kiro", Color32::from_rgb(0x90, 0x46, 0xff)),
        _ => return None,
    })
}

/// El ejecutable sin carpetas ni extensión, y con el nombre con el que se conoce al agente.
fn id(command: &str) -> String {
    let name = Path::new(command)
        .file_stem()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match name.as_str() {
        "antigravity" => "agy",
        "claude-code" | "claudecode" => "claude",
        "cursor" => "cursor-agent",
        "gemini-cli" => "gemini",
        "kilocode" | "kilo-code" => "kilo",
        "mistral-vibe" => "vibe",
        "qwen-code" => "qwen",
        "copilot-cli" => "copilot",
        "kiro" => "kiro-cli",
        _ => return name,
    }
    .to_owned()
}

pub fn paint(ui: &mut Ui, rect: Rect, name: &str, command: &str) {
    let id = id(command);
    if let Some(logo) = logo(&id) {
        let image = Image::new(logo.source).tint(logo.tint.unwrap_or(Color32::WHITE));
        image.paint_at(ui, rect);
        return;
    }
    // El mismo nombre da siempre el mismo color.
    let hash = id.bytes().fold(2_166_136_261_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    });
    let fill: Color32 = Hsva::new((hash % 360) as f32 / 360.0, 0.62, 0.55, 1.0).into();
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(6), fill);
    let initial = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map_or('?', |c| c.to_uppercase().next().unwrap_or(c));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional(rect.height() * 0.62),
        Color32::WHITE,
    );
}
