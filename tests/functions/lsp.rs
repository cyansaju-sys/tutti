use super::*;

/// Un servidor de mentira: contesta a `initialize`, pregunta la configuración y, al abrir un
/// archivo, publica un error en su primera línea.
const FAKE: &str = r#"
import json, sys
def read():
    n = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line: sys.exit()
        if line == b"\r\n": break
        n = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(n))
def send(m):
    body = json.dumps(m).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
while True:
    m = read()
    if m.get("method") == "initialize":
        send({"jsonrpc": "2.0", "id": m["id"], "result": {"capabilities": {}}})
        send({"jsonrpc": "2.0", "id": 7, "method": "workspace/configuration", "params": {"items": [{}]}})
    if m.get("method") == "textDocument/didOpen":
        uri = m["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri,
            "diagnostics": [{"severity": 1, "message": "roto", "range": {"start": {"line": 0}}}]}})
"#;

#[test]
fn talks_to_a_server_and_collects_its_errors() {
    if Command::new("python3").arg("--version").output().is_err() {
        return;
    }
    let root = std::env::temp_dir();
    let server = Server {
        program: "python3",
        args: &["-c", FAKE],
    };
    let mut client = Client::start(&server, &root, Arc::new(|| {})).unwrap();
    let wait = |done: &dyn Fn() -> bool| {
        for _ in 0..500 {
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("el servidor no contestó");
    };
    wait(&|| client.shared.ready.load(Ordering::Acquire));
    let file = root.join("a.rs");
    client.sync(&file, "rust", "fn");
    let shared = client.shared.clone();
    wait(&|| !shared.diagnostics.lock().unwrap().is_empty());
    assert_eq!(shared.diagnostics.lock().unwrap()[&file][0].message, "roto");
}

#[test]
fn uris_round_trip() {
    let path = Path::new("/tmp/con espacio/ñ#.rs");
    assert_eq!(path_of(&uri(path)).as_deref(), Some(path));
}

#[test]
fn messages_round_trip_and_hints_are_ignored() {
    let mut buffer = Vec::new();
    let message = json!({ "a": "ñ" });
    write_message(&mut buffer, &message).unwrap();
    assert_eq!(read_message(&mut buffer.as_slice()), Some(message));

    let found = problems_of(
        Path::new("a.rs"),
        &json!([
            { "severity": 2, "message": "sin usar\ndetalle", "range": { "start": { "line": 4 } } },
            { "severity": 4, "message": "pista" }
        ]),
    );
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].warning, found[0].line), (true, Some(5)));
    assert_eq!(found[0].message, "sin usar");
}
