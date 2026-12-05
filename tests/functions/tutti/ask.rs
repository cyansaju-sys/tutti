use super::*;

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tutti-ask-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn agent(command: &str) -> Agent {
    Agent {
        name: command.to_owned(),
        command: command.to_owned(),
        path: PathBuf::from(command),
        args: Vec::new(),
        custom: false,
    }
}

#[test]
fn claude_is_preferred_over_the_first_agent() {
    let agents = [agent("codex"), agent("claude")];
    assert_eq!(preferred(&agents).unwrap().command, "claude");
    assert_eq!(preferred(&agents[..1]).unwrap().command, "codex");
    assert!(preferred(&[]).is_none());
}

#[test]
fn prompts_name_the_folder_the_project_uses() {
    let dir = project("folder");
    assert!(plan(&dir, "Exportar a CSV").contains(".tutti/specs/exportar-a-csv"));
    std::fs::create_dir(dir.join(".agents")).unwrap();
    assert!(apply(&dir, "login").contains(".agents/specs/login"));
    // Lo que escribe el usuario llega tal cual.
    assert!(hook(&dir, "usa {dir} tal cual").contains("usa {dir} tal cual"));
}

#[test]
fn context_goes_to_agents_md_only_when_it_has_its_own_text() {
    let dir = project("context");
    let own = dir.join(".tutti/steering/contexto.md");
    assert_eq!(context_file(&dir), own);
    agents_md::write(&dir).unwrap();
    assert_eq!(context_file(&dir), own);
    std::fs::write(dir.join("AGENTS.md"), "# Mi proyecto\n").unwrap();
    assert_eq!(context_file(&dir), dir.join("AGENTS.md"));
    assert!(context_written(&dir));
}

#[test]
fn the_overview_template_never_overwrites_what_is_there() {
    let dir = project("overview");
    overview(&dir).unwrap();
    let file = dir.join(".tutti/docs/overview.md");
    std::fs::write(&file, "mío").unwrap();
    overview(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(file).unwrap(), "mío");
}
