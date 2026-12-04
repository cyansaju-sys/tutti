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
