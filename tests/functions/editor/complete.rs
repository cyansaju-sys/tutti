use super::*;

fn options(text: &str, json: bool) -> Vec<String> {
    at(text, text.len(), json, false).map_or_else(Vec::new, |c| c.options)
}

#[test]
fn offers_the_words_of_the_file_but_not_the_one_being_typed() {
    let text = "let nombre = Nodo;\nlet notas = 12;\nno";
    assert_eq!(options(text, false), ["nombre", "notas", "Nodo"]);
    assert!(options("solo", false).is_empty());
    assert!(options("casa\ncasa", false).is_empty());
    assert!(options("uno dos\n", false).is_empty());
}

#[test]
fn the_range_covers_only_the_typed_word() {
    let found = at("año añ", "año añ".len(), false, false).unwrap();
    assert_eq!(&"año añ"[found.range], "añ");
    assert_eq!(found.options, ["año"]);
    assert!(at("abc ab", 1, false, false).is_none());
}

#[test]
fn json_quotes_the_word_and_suggests_known_keys() {
    let text = "{\"scripts\": {}, \"scope\": \"x\",\n  sc";
    assert_eq!(options(text, true), ["\"sc\"", "\"scope\"", "\"scripts\""]);
    assert!(options("{\"a\": \"sc", true).is_empty());
    assert!(options("{\"a\": true", true).is_empty());
}
