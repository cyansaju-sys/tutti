use super::*;

#[test]
fn offers_no_tools_outside_tutti() {
    let ask = |method| offline(&json!({ "id": 1, "method": method })).unwrap();
    assert_eq!(ask("tools/list")["result"]["tools"], json!([]));
    assert_eq!(ask("initialize")["result"]["serverInfo"]["name"], "tutti");
    assert_eq!(ask("other")["error"]["code"], -32601);
    assert!(offline(&json!({ "method": "notifications/initialized" })).is_none());
}
