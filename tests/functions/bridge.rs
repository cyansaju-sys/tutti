use super::*;

#[test]
fn only_the_reply_to_the_request_counts() {
    let output = "aviso suelto\n{\"id\":9,\"result\":1}\n{\"id\":1,\"result\":{\"a\":2}}\n";
    assert_eq!(answer(output).unwrap().unwrap()["a"], 2);
    let failed = answer("{\"id\":1,\"error\":\"roto\"}").unwrap();
    assert_eq!(failed.unwrap_err(), "roto");
    assert!(answer("nada").is_none());
}

#[test]
fn the_script_is_found_next_to_the_code() {
    assert!(folder().is_some_and(|dir| dir.join("usage.mjs").is_file()));
}

#[test]
#[ignore = "necesita Node: cargo test -- --ignored"]
fn node_answers_through_the_bridge() {
    let error = call("nope", json!({}), Duration::from_secs(10)).unwrap_err();
    assert!(error.contains("nope"), "{error}");
}

#[test]
#[ignore = "necesita Node: cargo test -- --ignored"]
fn a_trailing_slash_does_not_hide_the_history() {
    let project = env!("CARGO_MANIFEST_DIR");
    let list = |path: String| {
        let params = json!({ "project": path });
        let result = call("history", params, Duration::from_secs(60)).unwrap();
        result.as_array().map(Vec::len)
    };
    assert_eq!(list(format!("{project}/")), list(project.to_owned()));
}
