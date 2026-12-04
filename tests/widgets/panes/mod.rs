use super::*;

#[test]
fn agents_run_side_by_side_and_leave_when_they_finish() {
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    crate::ui::theme::apply(&ctx);
    let agent = |script: &str| Agent {
        name: "Mío".into(),
        command: "mio".into(),
        path: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        custom: true,
    };
    let mut panes = Panes::default();
    let root = Path::new("/");
    panes.open(&ctx, root, &agent("sleep 20"));
    panes.open(&ctx, root, &agent("exit 3"));
    assert_eq!(panes.groups.layout().visible(), [1, 2]);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        panes.tabs(ui, true);
        panes.grid(ui, root, true);
    });
    output.textures_delta.clear();
    let limit = Instant::now() + Duration::from_secs(5);
    while panes.panes.len() > 1 && Instant::now() < limit {
        std::thread::yield_now();
        panes.poll();
    }
    assert_eq!(panes.groups.layout().visible(), [1]);
    assert_eq!(panes.take_errors().len(), 1);
    panes.close(1);
    assert!(!panes.any());
}
