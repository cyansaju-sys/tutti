use super::*;

fn temp() -> PathBuf {
    // Una por prueba: corren a la vez.
    let thread = std::thread::current();
    let name = thread.name().unwrap_or_default().replace(':', "-");
    let dir = std::env::temp_dir().join(format!("tutti-forms-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn hook_needs_name_and_prompt() {
    let mut f = Form::new(Section::Hooks);
    assert!(f.create(&temp()).is_err());
    *f.value_mut("name") = "Revisar".into();
    assert_eq!(
        f.create(&temp()).unwrap_err(),
        "Escribe qué le pides al agente"
    );
}

#[test]
fn hook_file_is_valid_v1() {
    let dir = temp();
    let mut f = Form::new(Section::Hooks);
    *f.value_mut("name") = "Revisar al guardar".into();
    *f.value_mut("action") = "command".into();
    *f.value_mut("command") = "cargo fmt".into();
    let file = f.create(&dir).unwrap();
    assert!(file.ends_with("hooks/revisar-al-guardar.json"));
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(v["version"], "v1");
    assert_eq!(v["hooks"][0]["action"]["command"], "cargo fmt");
    assert_eq!(v["hooks"][0]["enabled"], true);
    assert!(f.create(&dir).is_err()); // ya existe
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn steering_and_skill_files() {
    let dir = temp();
    let mut s = Form::new(Section::Steering);
    *s.value_mut("name") = "API".into();
    *s.value_mut("inclusion") = "fileMatch".into();
    *s.value_mut("patterns") = "src/**/*.rs".into();
    let text = std::fs::read_to_string(s.create(&dir).unwrap()).unwrap();
    assert!(text.contains("inclusion: fileMatch\nfileMatchPattern: \"src/**/*.rs\""));
    let mut k = Form::new(Section::Skills);
    *k.value_mut("name") = "Revisar PRs".into();
    *k.value_mut("description") = "Al revisar PRs".into();
    let file = k.create(&dir).unwrap();
    assert!(file.ends_with("skills/revisar-prs/SKILL.md"));
    assert!(
        std::fs::read_to_string(file)
            .unwrap()
            .starts_with("---\nname: revisar-prs\ndescription: Al revisar PRs\n---")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_field_text_has_its_translation() {
    // Las claves de los formularios no pasan por `t("…")` y la prueba general no las ve.
    let key = |s: &&str| {
        let prefix = s.split('.').next().unwrap_or_default();
        ["hf", "stf", "skf", "tt"].contains(&prefix)
    };
    for field in [HOOK, STEERING, SKILL].into_iter().flatten() {
        let mut texts = vec![field.label, field.hint];
        match &field.input {
            Input::Text(hint) | Input::Long(hint) => texts.push(hint),
            Input::Select(options) => texts.extend(options.iter().flat_map(|o| [o.1, o.2])),
            Input::Choice(options) => texts.extend(options.iter().map(|o| o.1)),
            Input::AskAgent => {}
        }
        for found in texts.into_iter().filter(key) {
            assert!(!t(found).is_empty(), "{found}");
        }
    }
}
