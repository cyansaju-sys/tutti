use eframe::egui::{Key, Modifiers, Rect, Vec2};

use super::*;

fn press(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn enter_queues_while_answering_and_escape_stops() {
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    let mut panel = ChatPanel::default();
    let mut chat = Chat::default();
    let wake: crate::functions::editor::lsp::Wake = std::sync::Arc::new(|| {});
    chat.sync(Some(Path::new("/p")), &wake);
    chat.conversation.running = true;
    let frame = |panel: &mut ChatPanel, chat: &mut Chat, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(700.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            // Sin pedir modelos: no hay que arrancar el puente.
            let mut view = panel.views.remove(&chat.id).unwrap_or_default();
            let focus = std::mem::take(&mut panel.focus);
            panel.inputs.clear();
            let place = Place {
                project: Path::new("/p"),
                branch: None,
                compact: false,
                file: Some(Path::new("/p/a.rs")),
                selected: None,
            };
            panel.composer(ui, chat, &place, &mut view, focus);
            panel.views.insert(chat.id, view);
        });
        output.textures_delta.clear();
    };
    panel.insert(&chat, "hola");
    for _ in 0..2 {
        frame(&mut panel, &mut chat, Vec::new());
    }
    assert!(panel.has_focus(&ctx));
    frame(
        &mut panel,
        &mut chat,
        vec![press(Key::Tab, Modifiers::SHIFT)],
    );
    assert_eq!(chat.mode, crate::functions::chat::Mode::Manual);
    frame(
        &mut panel,
        &mut chat,
        vec![press(Key::Enter, Modifiers::NONE)],
    );
    // El archivo abierto va con el mensaje.
    assert_eq!(chat.queued(), ["hola\n\n@a.rs"]);
    assert!(panel.views[&chat.id].input.is_empty());
    frame(
        &mut panel,
        &mut chat,
        vec![press(Key::Escape, Modifiers::NONE)],
    );
    assert!(chat.queued().is_empty());
    // Sin escribir nada se manda el archivo solo.
    frame(
        &mut panel,
        &mut chat,
        vec![press(Key::Enter, Modifiers::NONE)],
    );
    assert_eq!(chat.queued(), ["@a.rs"]);
}

/// Dibuja sin ventana la columna, la conversación y las listas, y devuelve lo escrito.
#[test]
fn the_whole_panel_draws_with_its_lists() {
    let dir = std::env::temp_dir().join(format!("tutti-panel-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(".tutti/specs/login")).unwrap();
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    let mut panel = ChatPanel::default();
    let mut chat = Chat::default();
    let place = Place {
        project: &dir,
        branch: Some("main"),
        compact: false,
        file: None,
        selected: None,
    };
    let frame = |panel: &mut ChatPanel, chat: &mut Chat, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1400.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            egui::Panel::left("column").show(ui, |ui| {
                panel.sessions(ui, chat, &dir, |_| {});
            });
            egui::CentralPanel::default().show(ui, |ui| panel.show(ui, chat, &place));
        });
        output.textures_delta.clear();
    };
    panel.insert(&chat, "#specs:");
    for _ in 0..3 {
        frame(&mut panel, &mut chat, Vec::new());
    }
    frame(
        &mut panel,
        &mut chat,
        vec![press(Key::Enter, Modifiers::NONE)],
    );
    assert_eq!(panel.views[&chat.id].input, "#spec:login ");
    assert!(chat.conversation.messages.is_empty());
    assert_eq!(panel.inputs.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_side_question_panel_draws_wide_and_narrow() {
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    egui_extras::install_image_loaders(&ctx);
    let mut panel = ChatPanel::default();
    let mut chat = Chat::default();
    chat.aside_open = true;
    chat.asides.push(crate::functions::chat::Aside {
        id: 1,
        question: "¿qué rama es?".into(),
        answer: "La `rust`.".into(),
        ..Default::default()
    });
    panel.focus_aside = true;
    let place = Place {
        project: Path::new("/p"),
        branch: None,
        compact: false,
        file: None,
        selected: None,
    };
    for width in [900.0, 400.0] {
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, 600.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| panel.show(ui, &mut chat, &place));
            output.textures_delta.clear();
        }
        assert!(!panel.inputs.is_empty());
    }
}
