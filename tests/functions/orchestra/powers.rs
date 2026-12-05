use super::*;

#[test]
fn nothing_is_listed_without_a_powers_folder() {
    let project = std::env::temp_dir().join(format!("tutti-powers-{}", std::process::id()));
    std::fs::create_dir_all(&project).unwrap();
    assert!(list(&project).is_empty());

    let power = project.join(".tutti/powers/db");
    std::fs::create_dir_all(&power).unwrap();
    std::fs::write(
        power.join("plugin.json"),
        r#"{"description":"Consultas a la base","keywords":["sql"]}"#,
    )
    .unwrap();
    let found = list(&project);
    let line = &summaries(&found, "revisa esta consulta SQL")[0];
    assert_eq!(line["name"], "db");
    assert_eq!(line["matches"], true);
    assert!(summaries(&found, "otra cosa")[0].get("matches").is_none());
    std::fs::remove_dir_all(project).unwrap();
}

#[test]
fn reads_keywords_from_the_old_header() {
    let raw = "---\nname: x\nkeywords: [a, \"b c\"]\n---\n# x";
    assert_eq!(header_keywords(raw), ["a", "b c"]);
}

#[test]
fn a_power_is_installed_once_and_a_plain_folder_never() {
    let base = std::env::temp_dir().join(format!("tutti-power-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (project, source) = (base.join("p"), base.join("consultas"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&source).unwrap();
    assert!(install(Some(&project), &source).is_err());
    std::fs::write(source.join("plugin.json"), r#"{"name":"consultas"}"#).unwrap();
    let target = install(Some(&project), &source).unwrap();
    assert!(target.join("plugin.json").is_file());
    assert!(install(Some(&project), &source).is_err());
    let found = installed(Some(&project));
    assert!(
        found
            .iter()
            .any(|(p, global)| p.name == "consultas" && !global)
    );
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn the_list_says_what_a_power_brings() {
    let dir = std::env::temp_dir().join(format!("tutti-contents-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("skills/uno")).unwrap();
    std::fs::create_dir_all(dir.join("steering")).unwrap();
    std::fs::write(dir.join("steering/guia.md"), "").unwrap();
    std::fs::write(dir.join("plugin.json"), r#"{"name":"demo"}"#).unwrap();
    let power = parse(&dir).unwrap();
    assert_eq!(contents(&power), "1 steering · 1 skills");
    let _ = std::fs::remove_dir_all(dir);
}
