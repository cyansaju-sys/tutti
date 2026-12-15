use super::*;

fn mod_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tutti-mods-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn reads_the_events_a_mod_listens_to() {
    assert_eq!(
        listens("#!/bin/sh\n# hooks: send, Done\n"),
        ["send", "done"]
    );
    assert_eq!(listens("// hook: done\n"), ["done"]);
    assert!(listens("echo hola\n").is_empty());
}

#[test]
fn only_the_mods_of_that_event_are_found() {
    let dir = mod_dir("find");
    std::fs::write(dir.join("a.sh"), "# hooks: send\n").unwrap();
    std::fs::write(dir.join("b.sh"), "# hooks: done\n").unwrap();
    std::fs::write(dir.join("c.txt"), "# hooks: send\n").unwrap();
    let dirs = vec![dir.clone()];
    assert_eq!(find_in(&dirs, Event::Send).len(), 1);
    assert_eq!(find_in(&dirs, Event::Done).len(), 1);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn send_mods_rewrite_in_chain_and_can_block() {
    let dir = mod_dir("chain");
    let write = |name: &str, body: &str| std::fs::write(dir.join(name), body).unwrap();
    write(
        "1.sh",
        "# hooks: send\necho '{\"text\":\"uno\",\"message\":\"a\"}'\n",
    );
    write(
        "2.sh",
        "# hooks: send\necho '{\"message\":\"b\",\"block\":\"no\"}'\n",
    );
    write("3.sh", "# hooks: send\necho '{\"text\":\"tres\"}'\n");
    let context = Context {
        project: &dir,
        agent: "claude",
        mode: "auto",
        session: None,
        text: "hola",
        reply: "",
    };
    let outcome = run_in(
        &find_in(std::slice::from_ref(&dir), Event::Send),
        Event::Send,
        &context,
    );
    assert_eq!(outcome.text.as_deref(), Some("uno"));
    assert_eq!(outcome.message.as_deref(), Some("a\n\nb"));
    assert_eq!(outcome.block.as_deref(), Some("no"));
    std::fs::remove_dir_all(dir).ok();
}
