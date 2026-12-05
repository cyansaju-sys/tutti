use super::*;

fn frame(ctx: &egui::Context, tree: &mut FileTree, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 500.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        tree.ui(ui, Action::ALL);
        tree.dialogs(ui.ctx());
    });
    output.textures_delta.clear();
}

fn key(key: Key) -> Vec<egui::Event> {
    vec![egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}

fn click(at: Pos2, button: egui::PointerButton) -> [Vec<egui::Event>; 3] {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    [
        vec![egui::Event::PointerMoved(at)],
        vec![press(true)],
        vec![press(false)],
    ]
}

#[test]
fn mouse_and_keyboard_drive_the_tree() {
    let root = std::env::temp_dir().join(format!("tutti-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.rs"), "").unwrap();
    std::fs::write(root.join("src/lib.rs"), "").unwrap();
    std::fs::write(root.join("README.md"), "").unwrap();

    let ctx = egui::Context::default();
    let mut tree = FileTree::default();
    tree.set_root(root.clone());
    tree.root_open = true;
    frame(&ctx, &mut tree, Vec::new());

    // Clic en la primera fila (la carpeta «src»): se despliega.
    for events in click(pos2(100.0, 34.0), egui::PointerButton::Primary) {
        frame(&ctx, &mut tree, events);
    }
    assert!(tree.expanded.contains(&root.join("src")));
    assert!(tree.keys);

    // ↓ y Enter abren el archivo de debajo.
    frame(&ctx, &mut tree, key(Key::ArrowDown));
    frame(&ctx, &mut tree, key(Key::Enter));
    let opened = tree
        .take_events()
        .into_iter()
        .any(|e| matches!(e, TreeEvent::OpenFile(p) if p == root.join("src/lib.rs")));
    assert!(opened);

    // Supr pregunta antes y Esc lo cancela sin borrar nada.
    frame(&ctx, &mut tree, key(Key::Delete));
    assert!(tree.asking.is_some());
    for _ in 0..3 {
        frame(&ctx, &mut tree, Vec::new());
    }
    frame(&ctx, &mut tree, key(Key::Escape));
    assert!(tree.asking.is_none());
    assert!(root.join("src/lib.rs").is_file());

    // Clic derecho: se abre el menú de la fila.
    for events in click(pos2(100.0, 58.0), egui::PointerButton::Secondary) {
        frame(&ctx, &mut tree, events);
    }
    frame(&ctx, &mut tree, Vec::new());
    assert!(egui::Popup::is_any_open(&ctx));

    // Renombrar una carpeta abierta la deja abierta y avisa a las pestañas.
    tree.apply_name(
        Naming::Rename {
            path: root.join("src"),
            is_dir: true,
        },
        "code",
    );
    assert!(tree.expanded.contains(&root.join("code")));
    let renamed = tree
        .take_events()
        .into_iter()
        .any(|e| matches!(e, TreeEvent::Renamed { to, .. } if to == root.join("code")));
    assert!(renamed);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_closed_compact_folder_shows_only_the_parent() {
    let root = std::env::temp_dir().join(format!("tutti-compact-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("skills/design")).unwrap();
    std::fs::write(root.join("skills/design/SKILL.md"), "").unwrap();

    let mut tree = FileTree::default();
    tree.set_root(root.clone());
    let names = |row: &Row| row.chain.iter().map(|e| e.name.clone()).collect::<Vec<_>>();

    let rows = tree.rows(&root);
    assert_eq!(rows.len(), 1);
    assert_eq!(names(&rows[0]), ["skills"]);

    // Al abrirla se llega hasta el final de la cadena de una vez.
    tree.activate(&rows[0]);
    let rows = tree.rows(&root);
    assert_eq!(names(&rows[0]), ["skills", "design"]);
    assert_eq!(rows.len(), 2);
    // La marca sigue en esa fila, para continuar con las flechas.
    assert_eq!(tree.cursor.as_ref(), Some(&rows[0].entry().path));

    tree.activate(&rows[0]);
    let rows = tree.rows(&root);
    assert_eq!(names(&rows[0]), ["skills"]);
    assert_eq!(rows.len(), 1);
    assert_eq!(tree.cursor.as_ref(), Some(&rows[0].entry().path));
    let _ = std::fs::remove_dir_all(&root);
}
