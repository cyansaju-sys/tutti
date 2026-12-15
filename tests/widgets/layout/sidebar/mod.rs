use super::*;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput};

#[test]
fn saved_order_ignores_unknown_ids_and_appends_missing_tabs() {
    let ids = ["git", "nada", "files", "git"].map(String::from);
    let tabs: Vec<&str> = ordered(&ids).iter().map(|t| t.id()).collect();
    assert_eq!(
        tabs,
        ["git", "files", "tutti", "agents", "search", "powers", "ai"]
    );
}

#[test]
fn dragging_an_icon_moves_it_without_selecting_it() {
    let ctx = egui::Context::default();
    let mut sidebar = Sidebar {
        tab: Tab::Files,
        open: true,
        order: Tab::ALL.to_vec(),
        dragged: None,
        git_changes: 3,
    };
    let mut frame = |events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(BAR_WIDTH, 400.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| sidebar.bar(ui, |_| {}));
        output.textures_delta.clear();
    };
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    // Del primer icono al tercero (8 px arriba; cada uno ocupa 36, con 6 de hueco).
    let (from, to) = (pos2(26.0, 26.0), pos2(26.0, 110.0));
    frame(Vec::new());
    frame(vec![Event::PointerMoved(from)]);
    frame(vec![press(from, true)]);
    frame(vec![Event::PointerMoved(to)]);
    frame(vec![press(to, false)]);
    frame(Vec::new());
    assert_eq!(sidebar.order[..3], [Tab::Tutti, Tab::Agents, Tab::Files]);
    assert!(sidebar.dragged.is_none());
    assert!(sidebar.tab == Tab::Files && sidebar.open);
}
