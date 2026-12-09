use super::*;

fn all(h: &mut Highlighter, text: &str) -> Vec<Span> {
    h.spans(text).unwrap().copied().collect()
}

#[test]
fn knows_common_languages() {
    for name in [
        "a.rs",
        "a.ts",
        "a.tsx",
        "a.js",
        "a.jsx",
        "a.mjs",
        "a.cjs",
        "a.mts",
        "a.astro",
        "a.py",
        "Cargo.toml",
        "a.go",
        "a.json",
        "a.yaml",
        "a.md",
        "Dockerfile",
        "a.sh",
        "a.c",
        "a.java",
        "a.html",
        "a.css",
    ] {
        assert!(Highlighter::for_path(Path::new(name)).is_some(), "{name}");
    }
}

#[test]
fn editing_gives_the_same_result_as_starting_over() {
    let versions = [
        "fn a() {\n    let x = 1;\n}\nfn b() {}\n",
        "fn a() {\n    let x = \"dos\";\n}\nfn b() {}\n",
        "/* abre\nfn a() {\n    let x = 1;\n}\nfn b() {}\n",
        "fn a() {\n    let x = 1;\n}\nfn b() {}\n",
        "fn a() {\n}\nfn b() {}\n",
        "\nfn a() {\n}\nfn b() {}\n\n",
        "",
        "let y = 2;",
    ];
    let mut live = Highlighter::for_language("rs").unwrap();
    for text in versions {
        let mut fresh = Highlighter::for_language("rs").unwrap();
        assert_eq!(all(&mut live, text), all(&mut fresh, text), "{text:?}");
        assert_eq!(
            all(&mut live, text).iter().map(|s| s.len).sum::<usize>(),
            text.len()
        );
    }
}

#[test]
fn colors_json_like_the_previous_app() {
    let text = r#"{"a": "b", "c": 1, "d": true}"#;
    let mut h = Highlighter::for_path(Path::new("a.json")).unwrap();
    let spans = all(&mut h, text);
    let color = |part: &str| {
        let at = text.find(part).unwrap();
        let mut end = 0;
        spans
            .iter()
            .find(|s| {
                end += s.len;
                at < end
            })
            .unwrap()
            .color
    };
    assert_eq!(color("\"a\""), [0x82, 0xaa, 0xff]);
    assert_eq!(color("\"b\""), [0x7c, 0xcb, 0x8b]);
    assert_eq!(color("1"), [0xf0, 0xb6, 0x7f]);
    assert_eq!(color("true"), [0xf0, 0xb6, 0x7f]);
}
