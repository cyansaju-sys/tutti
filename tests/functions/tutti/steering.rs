use super::*;

#[test]
fn header_says_when_it_is_delivered() {
    let s = parse(
        Path::new("api.md"),
        "---\ninclusion: fileMatch\nfileMatchPattern: ['src/**/*.rs', \"*.toml\"]\n---\n\n# API\n",
        false,
    );
    assert_eq!(s.inclusion, Inclusion::FileMatch);
    assert_eq!(s.patterns, ["src/**/*.rs", "*.toml"]);
    assert_eq!((s.name.as_str(), s.body.as_str()), ("api", "# API"));
    assert_eq!(
        parse(Path::new("a.md"), "texto", false).inclusion,
        Inclusion::Always
    );
}

#[test]
fn globs_like_the_original() {
    assert!(glob_matches("src/**/*.rs", "src/a.rs"));
    assert!(glob_matches("src/**/*.rs", "src/b/c/a.rs"));
    assert!(!glob_matches("src/**/*.rs", "lib/a.rs"));
    assert!(glob_matches("*.toml", "x/y/Cargo.toml"));
    assert!(!glob_matches("src/*.rs", "src/b/a.rs"));
    assert!(glob_matches("docs", "docs/a.md"));
    assert!(glob_matches("**/*.ts", "a.ts"));
    assert!(!glob_matches("*.ts", "a.tsx"));
}
