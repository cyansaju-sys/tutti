use super::*;
use crate::functions::orchestra::plan::roles;

#[test]
fn saving_keeps_what_the_form_does_not_know() {
    let original = "---\nname: x\ncolor: azul\ndifficulty: low\n---\n\n# X\n\nNota suelta.\n\n## Esp\n\nviejo\n\n## Ent\n\n## Desc\n\n## Más\n\nno tocar\n";
    let role = Role {
        name: "x".into(),
        title: "X".into(),
        difficulty: "high".into(),
        specialty: "nuevo".into(),
        ..Role::default()
    };
    let text = render(&role, original);
    for kept in [
        "color: azul",
        "Nota suelta.",
        "## Esp\n\nnuevo",
        "## Más\n\nno tocar",
    ] {
        assert!(text.contains(kept), "{kept}: {text}");
    }
    assert!(text.contains("difficulty: high") && !text.contains("viejo"));
}

#[test]
fn creates_renames_and_never_overwrites() {
    let project = std::env::temp_dir().join(format!("tutti-roles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    let role = |title: &str| Role {
        title: title.into(),
        depends_on: vec!["api".into()],
        ..Role::default()
    };
    save(&project, None, &role("Revisor de código")).unwrap();
    save(&project, None, &role("Api")).unwrap();
    assert!(save(&project, None, &role("Api")).is_err());
    assert!(save(&project, Some("api"), &role("Revisor de código")).is_err());
    let moved = save(&project, Some("api"), &role("Servidor")).unwrap();
    assert!(moved.ends_with("servidor.md") && !role_file(&project, "api").exists());
    let names: Vec<String> = roles(&project).into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["revisor-de-codigo", "servidor"]);
    let _ = std::fs::remove_dir_all(project);
}
