use super::*;

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tutti-search-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("node_modules")).unwrap();
    std::fs::write(
        dir.join("src/a.ts"),
        "const Foo = 1\nlet foobar = Foo + 2\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/b.md"), "sin nada\nfoo\n").unwrap();
    std::fs::write(dir.join("node_modules/x.js"), "foo").unwrap();
    std::fs::write(dir.join("bin.dat"), [102, 111, 111, 0, 1]).unwrap();
    dir
}

fn options(query: &str) -> Options {
    Options {
        query: query.into(),
        ..Options::default()
    }
}

fn rels(results: &Results) -> Vec<&str> {
    results.files.iter().map(|f| f.rel.as_str()).collect()
}

#[test]
fn finds_by_line_and_column_and_filters() {
    let dir = project("find");
    let found = search(&dir, &options("foo")).unwrap();
    assert_eq!(rels(&found), ["src/a.ts", "src/b.md"]);
    let at: Vec<_> = found.files[0]
        .matches
        .iter()
        .map(|m| (m.line, m.col))
        .collect();
    assert_eq!(at, [(1, 6), (2, 4), (2, 13)]);
    assert_eq!(found.total, 4);

    let total = |o: Options| search(&dir, &o).map(|r| r.total);
    let mut o = options("Foo");
    o.case_sensitive = true;
    assert_eq!(total(o), Ok(2));
    let mut o = options("foo");
    o.whole_word = true;
    assert_eq!(total(o), Ok(3));
    let mut o = options("fo+b");
    o.regex = true;
    assert_eq!(total(o.clone()), Ok(1));
    o.query = "(".into();
    assert!(total(o).is_err());

    let mut o = options("foo");
    o.include = "*.md".into();
    assert_eq!(rels(&search(&dir, &o).unwrap()), ["src/b.md"]);
    o.include.clear();
    o.exclude = "src/".into();
    assert_eq!(total(o), Ok(0));
    assert!(globs("*.ts")[0].is_match("src/x/a.ts").unwrap());
    assert!(!globs("src/*.ts")[0].is_match("src/x/a.ts").unwrap());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn replaces_keeping_line_endings_and_stays_inside() {
    let dir = project("replace");
    let file = dir.join("src/a.ts");
    std::fs::write(&file, "foo 1\r\nFoo 2\r\n").unwrap();
    let outside = project("outside").join("src/b.md");
    let done = replace_in_files(
        &dir,
        &options("foo"),
        "$1",
        &[file.clone(), outside.clone()],
    );
    assert_eq!(done, Ok((1, 2)));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "$1 1\r\n$1 2\r\n");
    assert_eq!(std::fs::read_to_string(outside).unwrap(), "sin nada\nfoo\n");

    let mut o = options(r"(\w+) = (\d)");
    o.regex = true;
    let re = matcher(&o).unwrap();
    let (text, count) = replace(&re, &o, "let x = 1\n", "$2 <- $1 [$&] $$", None);
    assert_eq!((text.as_str(), count), ("let 1 <- x [x = 1] $\n", 1));

    let o = options("a");
    let re = matcher(&o).unwrap();
    assert_eq!(ranges(&re, "a\na a", 10), [(0, 1), (2, 3), (4, 5)]);
    assert_eq!(replace(&re, &o, "a\na a", "b", Some(2)).0, "a\nb a");
    let _ = std::fs::remove_dir_all(dir);
}
