use super::*;

#[test]
fn items_take_their_status_from_checkbox_and_spec() {
    let project = std::env::temp_dir().join(format!("tutti-rm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    let spec = project.join(".tutti/specs/pagos");
    std::fs::create_dir_all(&spec).unwrap();
    std::fs::write(spec.join("tasks.md"), "- [x] a\n- [ ] b\n").unwrap();
    std::fs::write(
            project.join(".tutti/roadmap.md"),
            "# R\n## Fase 1 ##\n- [x] `init` — base\n  - sublista\n## Fase 2\n- [ ] Cobros con `pagos`\n- Algo suelto\n```\n- no cuenta\n```\n1. [ ] `luego`: después\n",
        )
        .unwrap();
    let r = state(&project);
    let titles: Vec<_> = r.phases.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Fase 1", "Fase 2"]);
    let status: Vec<_> = r.phases[1].items.iter().map(|i| i.status).collect();
    assert_eq!(status, [Status::Active, Status::Unknown, Status::Pending]);
    assert_eq!(
        (r.phases[1].items[0].done, r.phases[1].items[0].total),
        (1, 2)
    );
    assert_eq!(r.phases[1].items[2].text, "después");
    assert_eq!((r.current, r.next), (Some(1), Some((1, 0))));
    assert_eq!(r.rel, ".tutti/roadmap.md");
    let _ = std::fs::remove_dir_all(project);
}
