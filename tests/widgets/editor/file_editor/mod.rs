use super::*;

#[test]
fn opening_a_match_selects_it_and_ctrl_f_searches_it() {
    let file = std::env::temp_dir().join(format!("tutti-find-{}.txt", std::process::id()));
    std::fs::write(&file, "uno\ndós tres\n").unwrap();
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    let mut editor = FileEditor::default();
    let frame = |editor: &mut FileEditor, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            editor.ui(ui, None, None, true);
        });
        output.textures_delta.clear();
    };
    editor.open_at(file.clone(), 2, 4, 4);
    frame(&mut editor, Vec::new());
    frame(&mut editor, Vec::new());
    assert_eq!(editor.docs[0].selection, (8, 12));
    let press = egui::Event::Key {
        key: Key::F,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    frame(&mut editor, vec![press]);
    frame(&mut editor, Vec::new());
    let find = editor.find.as_ref().unwrap();
    assert_eq!(find.options.query, "tres");
    assert_eq!(find.matches(&editor.docs[0].text), Ok(vec![(9, 13)]));

    // Los símbolos de los botones están en las fuentes.
    for (font, glyphs) in [
        (FontId::proportional(12.0), "×…•"),
        (FontId::monospace(12.0), "↑↓"),
    ] {
        for glyph in glyphs.chars() {
            assert!(ctx.fonts_mut(|f| f.has_glyph(&font, glyph)), "{glyph}");
        }
    }
    let _ = std::fs::remove_file(file);
}

#[test]
fn each_indent_level_gets_its_own_range() {
    assert_eq!(indent_unit("a\n  b\n    c\n * d"), 2);
    assert_eq!(indent_unit("a\nb"), 4);
    assert_eq!(indent_levels("    x".chars(), 2), [(0, 2), (2, 4)]);
    assert_eq!(indent_levels("\t\tx y".chars(), 4), [(0, 1), (1, 2)]);
    assert_eq!(indent_levels("      x".chars(), 4), [(0, 4), (4, 6)]);
    assert!(indent_levels("x".chars(), 4).is_empty());
}

#[test]
fn tab_accepts_a_suggestion_and_escape_dismisses_it() {
    let file = std::env::temp_dir().join(format!("tutti-ghost-{}.txt", std::process::id()));
    std::fs::write(&file, "foo()").unwrap();
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    let mut editor = FileEditor::default();
    let frame = |editor: &mut FileEditor, key: Option<Key>| {
        let events = key.map(|key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0))),
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            editor.ui(ui, None, None, true);
        });
        output.textures_delta.clear();
    };
    let offer = |editor: &mut FileEditor| {
        let (path, text, cursor) = editor.caret().unwrap();
        let item = serde_json::json!({ "insertText": "a, b" });
        let found =
            crate::functions::ai::copilot::suggestion(path.into(), text.into(), cursor, &item);
        editor.set_suggestion(found.as_ref());
    };
    editor.open_at(file.clone(), 1, 4, 0);
    for _ in 0..3 {
        frame(&mut editor, None);
    }

    offer(&mut editor);
    frame(&mut editor, None);
    assert!(editor.suggestion_visible());
    frame(&mut editor, Some(Key::Escape));
    assert_eq!(
        editor.take_suggestion_answer(),
        Some(GhostAnswer::Dismissed)
    );
    assert_eq!(editor.docs[0].text, "foo()");
    assert!(editor.caret().is_some(), "Escape no suelta el texto");

    offer(&mut editor);
    frame(&mut editor, None);
    frame(&mut editor, Some(Key::Tab));
    assert_eq!(editor.take_suggestion_answer(), Some(GhostAnswer::Accepted));
    assert_eq!(editor.docs[0].text, "foo(a, b)");
    frame(&mut editor, None);
    assert_eq!(editor.docs[0].selection, (8, 8));
    let _ = std::fs::remove_file(file);
}
