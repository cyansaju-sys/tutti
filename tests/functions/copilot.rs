use super::*;

/// Copilot encendido y conectado a un servidor de mentira: lo enviado se lee del canal.
fn connected() -> (Copilot, Receiver<Value>) {
    let (outbox, sent) = channel();
    let (_, inbox) = channel();
    let mut copilot = Copilot::with(true);
    copilot.client = Some(Client {
        child: None,
        outbox,
        inbox,
    });
    copilot.ready = true;
    copilot.auth = Auth::SignedIn("ana".into());
    (copilot, sent)
}

fn methods(sent: &Receiver<Value>) -> Vec<String> {
    sent.try_iter()
        .filter_map(|m| m["method"].as_str().map(str::to_owned))
        .collect()
}

fn range(from: (u64, u64), to: (u64, u64)) -> Value {
    json!({
        "start": { "line": from.0, "character": from.1 },
        "end": { "line": to.0, "character": to.1 }
    })
}

#[test]
fn positions_count_utf16_units() {
    let text = "uno\na🎵ñ x";
    let at = text.find(" x").unwrap();
    assert_eq!(position(text, at), (1, 4));
    let back = offset(text, &json!({ "line": 1, "character": 4 }));
    assert_eq!(back, Some(at));
}

#[test]
fn asks_only_after_a_pause_in_typing() {
    let (mut copilot, sent) = connected();
    let path = Path::new("/p/a.py");
    let start = Instant::now();
    // Abrir el archivo o mover el cursor no pide nada.
    assert_eq!(copilot.observe(Some((path, "de", 2)), start), None);
    assert_eq!(copilot.observe(Some((path, "de", 1)), start), None);
    assert!(methods(&sent).is_empty());

    assert_eq!(copilot.observe(Some((path, "def", 3)), start), Some(PAUSE));
    assert!(methods(&sent).is_empty());
    copilot.observe(Some((path, "def", 3)), start + PAUSE);
    assert_eq!(
        methods(&sent),
        [
            "textDocument/didOpen",
            "textDocument/didFocus",
            "textDocument/inlineCompletion"
        ]
    );
    copilot.observe(Some((path, "def", 3)), start + PAUSE * 3);
    assert!(methods(&sent).is_empty());
}

#[test]
fn never_sends_secret_files_nor_without_session() {
    let (mut copilot, sent) = connected();
    let start = Instant::now();
    let secret = Path::new("/p/.env.local");
    copilot.observe(Some((secret, "A", 1)), start);
    copilot.observe(Some((secret, "AB", 2)), start);
    copilot.observe(Some((secret, "AB", 2)), start + PAUSE);
    assert!(methods(&sent).is_empty());

    copilot.auth = Auth::SignedOut;
    let path = Path::new("/p/a.py");
    copilot.observe(Some((path, "d", 1)), start);
    copilot.observe(Some((path, "de", 2)), start);
    copilot.observe(Some((path, "de", 2)), start + PAUSE);
    assert!(methods(&sent).is_empty());
}

#[test]
fn keeps_only_the_answer_to_the_last_request() {
    let (mut copilot, _sent) = connected();
    let path = Path::new("/p/a.py");
    copilot.complete(path, "x = ", 4);
    let first = copilot.next - 1;
    copilot.complete(path, "x = [", 5);
    let last = copilot.next - 1;
    let reply =
        |id, text: &str| json!({ "id": id, "result": { "items": [{ "insertText": text }] } });
    copilot.handle(&reply(first, "vieja"));
    assert!(copilot.suggestion().is_none());
    copilot.handle(&reply(last, "1]"));
    assert_eq!(copilot.suggestion().unwrap().insert, "1]");
}

#[test]
fn strips_what_is_already_written() {
    let item = json!({ "insertText": "foo(a, b)", "range": range((0, 0), (0, 5)) });
    let found = suggestion("/a".into(), "foo()".into(), 4, &item).unwrap();
    assert_eq!((found.insert.as_str(), found.end), ("a, b)", 5));
    // Si cambiaría algo anterior al cursor, no se muestra.
    assert!(suggestion("/a".into(), "bar()".into(), 4, &item).is_none());
}

#[test]
fn suggests_only_before_closers() {
    assert!(fits("f()\nmás", 2));
    assert!(fits("let x = ", 8));
    assert!(!fits("abc", 1));
}

#[test]
fn signs_in_with_a_device_code() {
    let (mut copilot, sent) = connected();
    copilot.auth = Auth::SignedOut;
    copilot.sign_in();
    let id = copilot.next - 1;
    copilot.handle(&json!({ "id": id, "result": {
        "userCode": "ABCD-1234", "verificationUri": "https://github.com/login/device"
    }}));
    assert!(
        matches!(copilot.auth(), Auth::Code { code, waiting: false, .. } if code == "ABCD-1234")
    );

    copilot.finish_sign_in();
    copilot.finish_sign_in();
    assert_eq!(methods(&sent), ["signIn", "workspace/executeCommand"]);
    let id = copilot.next - 1;
    copilot.handle(&json!({ "id": id, "result": { "status": "OK", "user": "ana" } }));
    assert_eq!(copilot.auth(), &Auth::SignedIn("ana".into()));
}

/// Con el servidor de verdad (`cargo test -- --ignored`): arranca y dice cómo está la sesión.
#[test]
#[ignore = "necesita Node y las dependencias de bridge/"]
fn the_real_server_reports_the_session() {
    let mut copilot = Copilot::with(true);
    let wake: Wake = std::sync::Arc::new(|| {});
    let start = Instant::now();
    while *copilot.auth() == Auth::Starting && start.elapsed() < Duration::from_secs(30) {
        copilot.sync(None, &wake);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        matches!(copilot.auth(), Auth::SignedOut | Auth::SignedIn(_)),
        "{:?}",
        copilot.auth()
    );
}

#[test]
fn shows_the_quota_in_the_usage_card() {
    let (mut copilot, sent) = connected();
    let now = Instant::now();
    copilot.refresh_quota(now);
    copilot.refresh_quota(now);
    assert_eq!(methods(&sent), ["checkQuota"]);
    let id = copilot.next - 1;
    copilot.handle(&json!({ "id": id, "result": {
        "completions": { "percentRemaining": 75.0, "unlimited": false },
        "chat": { "percentRemaining": 100, "unlimited": true },
        "premiumInteractions": { "percentRemaining": 0, "unlimited": false },
        "resetDate": "2027-01-01", "copilotPlan": "free"
    }}));
    let card = copilot.usage().unwrap();
    assert_eq!(card.limits.len(), 1);
    assert_eq!(card.limits[0].percent, 25.0);
    assert_eq!(card.limits[0].resets_at, 1_798_761_600_000);
    assert!(Copilot::with(false).usage().is_none());
}

#[test]
fn reads_calendar_dates() {
    assert_eq!(date_ms("1970-01-01"), Some(0));
    assert_eq!(date_ms("2024-03-01T10:00:00Z"), Some(1_709_251_200_000));
    assert_eq!(date_ms(""), None);
}
