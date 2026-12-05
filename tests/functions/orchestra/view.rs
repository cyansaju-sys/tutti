use super::*;
use crate::functions::orchestra::tests::hub;
use crate::functions::orchestra::{Delegation, session};

#[test]
fn shows_leader_inbox_and_tasks() {
    let hub = hub();
    let me = hub.me("a1").unwrap();
    let wanted = Delegation {
        task: "build".into(),
        ..Delegation::default()
    };
    hub.record(&me, "a2", "codex", "codex", &wanted);
    hub.state().notify("a2", "hello".into());
    hub.refresh_view();
    let view = hub.view();
    assert_eq!(view.leader.as_deref(), Some("a1"));
    assert_eq!(view.marks["a2"].inbox, 1);
    assert_eq!(view.tasks[0].caller, "claude");
    assert_eq!(view.tasks[0].status, Status::Working);

    hub.set_leader("a2");
    assert_eq!(hub.view().leader.as_deref(), Some("a2"));
    hub.set_leader("a9");
    assert_eq!(hub.view().leader.as_deref(), Some("a2"));

    // Las que siguen en marcha se quedan.
    hub.clear_finished();
    assert_eq!(hub.view().tasks.len(), 1);
    hub.unregister("a2");
    hub.clear_finished();
    assert!(hub.view().tasks.is_empty());
    assert!(hub.view().leader.is_none());
}

#[test]
fn asks_for_attention_once_per_question() {
    let hub = hub();
    let session = session::tests::fake(10);
    // Nunca ha dado salida «reciente»: cuenta como parado.
    session
        .parser
        .lock()
        .unwrap()
        .process(b"Do you want to proceed?");
    hub.state().panes[1].session = session;
    hub.refresh_view();
    hub.refresh_view();
    assert_eq!(hub.take_attention().len(), 1);
    assert!(hub.view().marks["a2"].asking);
}

#[test]
fn running_roles_needs_them_and_an_agent_in_the_project() {
    let hub = hub();
    let project = std::env::temp_dir().join(format!("tutti-roles-{}", std::process::id()));
    std::fs::create_dir_all(&project).unwrap();
    assert_eq!(
        hub.run_roles(&project, "x").unwrap_err(),
        t("m.hub.noRoles")
    );
    std::fs::create_dir_all(project.join(".tutti/agents")).unwrap();
    std::fs::write(project.join(".tutti/agents/api.md"), "# API\n").unwrap();
    assert_eq!(
        hub.run_roles(&project, "x").unwrap_err(),
        t("m.hub.noCaller")
    );
    assert_eq!(crate::functions::orchestra::plan::roles(&project).len(), 1);
    std::fs::remove_dir_all(project).unwrap();
}
