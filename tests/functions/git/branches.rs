use super::*;

#[test]
fn names_and_worktrees() {
    assert!(valid_name("feat/mi-rama"));
    for bad in ["", "-x", "a b", "a..b", "a/", "x.lock"] {
        assert!(!valid_name(bad), "{bad:?}");
    }
    let out = "worktree /r\nHEAD 0123456789\nbranch refs/heads/main\n\nworktree /r.worktrees/x\nHEAD abcdef0123\ndetached\nlocked\n";
    let found = parse_worktrees(out, Path::new("/r.worktrees/x/src"));
    assert!(found[0].main && !found[0].current);
    assert_eq!(found[0].branch.as_deref(), Some("main"));
    assert!(found[1].current && found[1].locked && found[1].branch.is_none());
    assert_eq!(
        worktree_folder(Path::new("/a/repo"), "feat/x"),
        Path::new("/a/repo.worktrees/feat-x")
    );
}
