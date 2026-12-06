use super::*;

#[test]
fn both_languages_have_the_same_keys() {
    let (es, en) = (texts(false), texts(true));
    assert!(!es.is_empty());
    let missing: Vec<_> = es.keys().filter(|k| !en.contains_key(*k)).collect();
    assert!(missing.is_empty(), "sin traducir: {missing:?}");
    assert_eq!(es.len(), en.len());
}

/// Una clave mal escrita dejaría un hueco en la pantalla.
#[test]
fn every_key_used_in_the_code_exists() {
    fn scan(dir: &std::path::Path, missing: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan(&path, missing);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n/mod.rs")
            {
                let code = std::fs::read_to_string(&path).unwrap();
                for call in ["t(\"", "tv(\""] {
                    for (at, _) in code.match_indices(call) {
                        let before = code[..at].chars().next_back();
                        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let key = code[at + call.len()..].split('"').next().unwrap();
                        if !texts(false).contains_key(key) {
                            missing.push(format!("{}: {key}", path.display()));
                        }
                    }
                }
            }
        }
    }
    let mut missing = Vec::new();
    scan(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut missing,
    );
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn automatic_follows_the_system() {
    assert!(!is_english(Pref::Auto, "es_PE.UTF-8"));
    assert!(is_english(Pref::Auto, "en_US.UTF-8"));
    assert!(is_english(Pref::Auto, "fr_FR"));
    assert!(!is_english(Pref::Es, "en_US"));
}
