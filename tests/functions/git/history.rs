use super::*;

fn commit(hash: &str, parents: &[&str]) -> Commit {
    Commit {
        hash: hash.into(),
        parents: parents.iter().map(|p| (*p).to_owned()).collect(),
        ..Commit::default()
    }
}

#[test]
fn a_merge_opens_a_second_lane_that_joins_the_first() {
    let (rows, lanes) = layout(&[
        commit("m", &["a", "b"]),
        commit("a", &["base"]),
        commit("b", &["base"]),
        commit("base", &[]),
    ]);
    assert_eq!(lanes, 2);
    assert_eq!(rows[0].parents.len(), 2);
    assert_eq!((rows[1].lane, rows[2].lane), (0, 1));
    // La segunda rama baja al carril donde ya se espera la base.
    assert_eq!(rows[2].parents[0].lane, 0);
    assert!(rows[3].incoming && rows[3].parents.is_empty());
}

#[test]
fn unrelated_tips_do_not_break_the_layout() {
    let (rows, lanes) = layout(&[commit("x", &[]), commit("y", &["z"]), commit("z", &[])]);
    assert_eq!(rows.len(), 3);
    assert_eq!(lanes, 1);
    assert!(!rows[1].incoming && rows[2].incoming);
}

#[test]
fn operations_reject_bad_input() {
    let hash = "0123456789";
    assert!(arguments(&Operation::Tag("-x".into()), hash, false).is_none());
    assert!(arguments(&Operation::Rebase, "--exec=x", false).is_none());
    assert_eq!(
        arguments(&Operation::Revert, hash, true).unwrap(),
        ["revert", "--no-edit", "-m", "1", hash]
    );
    let found = join_summary("M\0a b.rs\0D\0c\0", "3\t1\ta b.rs\0-\t-\tc\0");
    assert_eq!(
        (found[0].added, found[0].deleted, found[1].status),
        (3, 1, 'D')
    );
}

#[test]
fn file_log_lists_only_commits_that_touched_the_file() {
    let root = std::env::temp_dir().join(format!("tutti-filelog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let git = |args: &[&str]| run(&root, args).unwrap();
    git(&["init", "-q"]);
    git(&["config", "user.email", "t@t"]);
    git(&["config", "user.name", "t"]);
    for (file, text, message) in [
        ("a.txt", "1", "uno"),
        ("b.txt", "1", "otro"),
        ("a.txt", "2", "dos"),
    ] {
        std::fs::write(root.join(file), text).unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", message]);
    }
    let subjects: Vec<String> = file_log(&root, "a.txt")
        .into_iter()
        .map(|c| c.subject)
        .collect();
    assert_eq!(subjects, ["dos", "uno"]);
    // Trae la fecha local ya formateada («día/mes/año, hora»).
    let date = &file_log(&root, "a.txt")[0].date;
    assert!(date.contains('/') && date.contains(':'), "{date}");
    let _ = std::fs::remove_dir_all(&root);
}
