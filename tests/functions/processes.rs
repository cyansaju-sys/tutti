use super::*;

#[test]
fn reads_the_session_even_with_spaces_in_the_name() {
    assert_eq!(session_of("42 (npm run (dev)) S 7 40 39 0 -1"), Some(39));
    assert_eq!(session_of("basura"), None);
}

/// Un shell como el de una terminal, con algo en segundo plano que no atiende a los avisos.
#[cfg(target_os = "linux")]
#[test]
fn ends_what_the_shell_left_running() {
    use std::os::unix::process::CommandExt;
    use std::time::{Duration, Instant};

    let mut command = std::process::Command::new("sh");
    command.args(["-c", "(trap '' HUP TERM; sleep 30) & wait"]);
    // SAFETY: `setsid` se puede llamar entre `fork` y `exec`.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut shell = command.spawn().unwrap();
    let started = Instant::now();
    while members(shell.id()).len() < 2 && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(members(shell.id()).len() >= 2);

    end_session(shell.id());
    let _ = shell.wait();
    let started = Instant::now();
    while !members(shell.id()).is_empty() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(members(shell.id()).is_empty());
}
