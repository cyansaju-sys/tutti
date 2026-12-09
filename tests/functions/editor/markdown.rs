use super::*;

fn text(t: &str, style: Style) -> Inline {
    Inline::Text(t.into(), style)
}

#[test]
fn front_matter_is_split_from_body() {
    let (meta, body) = front_matter("---\ninclusion: auto\nname: api\n---\n# Hola\n");
    assert_eq!(meta[1], ("name".into(), "api".into()));
    assert_eq!(body, "# Hola\n");
    assert_eq!(front_matter("---\nsin cierre").1, "---\nsin cierre");
}

#[test]
fn lists_tasks_and_code() {
    let found = blocks("## T\n- [x] a\n  - b\n1. c\n\n```rs\n# no es título\n```\n");
    assert_eq!(found[0], Block::Heading(2, "T".into()));
    let Block::List(items) = &found[1] else {
        panic!("lista");
    };
    assert_eq!((items[0].done, items[1].depth), (Some(true), 1));
    assert_eq!(items[2].number.as_deref(), Some("1"));
    assert_eq!(found[2], Block::Code("rs".into(), "# no es título".into()));
}

#[test]
fn tables_keep_pipes_inside_code() {
    let found = blocks("| a | b |\n|:--|--:|\n| `x|y` | 2 |");
    let Block::Table { head, align, rows } = &found[0] else {
        panic!("tabla");
    };
    assert_eq!(head, &["a", "b"]);
    assert_eq!(align, &[Align::Left, Align::Right]);
    assert_eq!(rows[0], ["`x|y`", "2"]);
}

#[test]
fn inline_styles_and_links() {
    let bold = Style {
        bold: true,
        ..Style::default()
    };
    assert_eq!(
        inline("a **b** snake_case_x"),
        [
            text("a ", Style::default()),
            text("b", bold),
            text(" snake_case_x", Style::default())
        ]
    );
    let link = Style {
        link: Some("https://a.dev".into()),
        ..Style::default()
    };
    assert_eq!(inline("[ver](https://a.dev)"), [text("ver", link)]);
    assert_eq!(
        inline("[x](javascript:1)"),
        [text("[x](javascript:1)", Style::default())]
    );
    assert_eq!(inline("ñ * é <br>")[1], Inline::Break);
}

#[test]
fn images_local_html_and_badges() {
    let image = |src: &str, width, link: Option<&str>| Inline::Image {
        src: src.into(),
        alt: "a".into(),
        width,
        link: link.map(str::to_owned),
    };
    assert_eq!(
        inline("![a](./docs/x.png \"t\")"),
        [image("./docs/x.png", None, None)]
    );
    assert_eq!(
        inline("<img src=\"x.png\" width=\"120\" alt=\"a\" />"),
        [image("x.png", Some(120.0), None)]
    );
    assert_eq!(
        inline("[![a](https://i.dev/b.svg)](https://a.dev)"),
        [image("https://i.dev/b.svg", None, Some("https://a.dev"))]
    );
}

#[test]
fn html_tags_and_comments() {
    let found = blocks(
        "<div align=\"center\">\n  <h2>Hola</h2>\n  <sub>nota</sub>\n</div>\n<!-- fuera\n -->\n<table>\n<tr>\n",
    );
    assert_eq!(
        found,
        [Block::Aligned(
            Align::Center,
            vec![
                Block::Heading(2, "Hola".into()),
                Block::Paragraph("<sub>nota</sub>".into())
            ]
        )]
    );
    let bold = Style {
        bold: true,
        ..Style::default()
    };
    assert_eq!(
        inline("<sub><b>a</b></sub> <config>"),
        [text("a", bold), text(" <config>", Style::default())]
    );
    assert_eq!(
        blocks("`<!-- a -->`"),
        [Block::Paragraph("`<!-- a -->`".into())]
    );
}
