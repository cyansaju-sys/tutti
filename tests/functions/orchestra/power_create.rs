use super::*;

#[test]
fn mcp_values_are_only_written_when_asked() {
    let spec = Spec {
        name: "db".into(),
        command: "npx".into(),
        env: BTreeMap::from([("TOKEN".to_owned(), "secreto".to_owned())]),
        ..Spec::default()
    };
    assert_eq!(mcp_entry(&spec, false)["env"]["TOKEN"], "");
    assert_eq!(mcp_entry(&spec, true)["env"]["TOKEN"], "secreto");
}

#[test]
fn a_new_power_copies_what_was_picked_and_never_overwrites() {
    let base = std::env::temp_dir().join(format!("tutti-create-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let project = base.join("p");
    let skill = project.join(".tutti/skills/revisar");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(skill.join("SKILL.md"), "# Revisar").unwrap();
    std::fs::create_dir_all(project.join(".tutti/hooks")).unwrap();
    std::fs::write(project.join(".tutti/hooks/fmt.json"), "{}").unwrap();

    let mut draft = Draft {
        name: "equipo".into(),
        keywords: "revisión, , estilo".into(),
        ..Draft::default()
    };
    let root = base.join("powers");
    assert!(create_in(&root, Some(&project), &draft).is_err());
    draft.skills.insert("revisar".into());
    draft.skills.insert("../fuera".into());
    let made = create_in(&root, Some(&project), &draft).unwrap();
    assert!(made.join("skills/revisar/SKILL.md").is_file());
    assert!(made.join("POWER.md").is_file());
    // Lo que no se eligió no entra.
    assert!(!made.join("hooks").exists());
    let plugin = std::fs::read_to_string(made.join("plugin.json")).unwrap();
    assert!(plugin.contains("revisión") && plugin.contains("estilo"));
    assert!(create_in(&root, Some(&project), &draft).is_err());
    assert!(made.join("plugin.json").is_file());
    let _ = std::fs::remove_dir_all(base);
}
