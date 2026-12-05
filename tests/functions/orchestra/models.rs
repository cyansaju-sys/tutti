use super::*;

#[test]
fn takes_the_last_real_model_of_a_log() {
    let log = r#"{"model":"old"} {"model":"claude-opus-5-5"} {"model":"<synthetic>"}"#;
    assert_eq!(last_model(log).as_deref(), Some("claude-opus-5-5"));
    assert_eq!(last_model("nothing"), None);
}

#[test]
fn parses_model_lists() {
    let table = "Available models\n\x1b[32mgpt-5\x1b[0m\tGPT 5\n-----\nsonnet  Sonnet\n";
    assert_eq!(parse_list(table, true), ["gpt-5", "sonnet"]);
    assert_eq!(parse_list("a/b\n\n----\na/b\nc d\n", false), ["a/b", "c d"]);
}
