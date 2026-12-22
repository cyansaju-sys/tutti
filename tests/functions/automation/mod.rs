use super::*;

/// Un instante local de ese día de la semana (0 = lunes), hora y minuto: se busca recorriendo
/// una semana entera, para no depender de la zona horaria de quien corre la prueba.
fn at(weekday: u32, hour: u32, minute: u32) -> u64 {
    let start = 1_700_000_000;
    (0..7 * 24 * 60)
        .map(|n| start + n * 60)
        .find(|&secs| local_time(secs) == Some((weekday, hour, minute)))
        .unwrap()
}

#[test]
fn schedules_round_trip_through_their_text() {
    for text in [
        "manual",
        "daily 09:00",
        "weekly mon 09:30",
        "weekly sun 23:59",
    ] {
        assert_eq!(Schedule::parse(text).unwrap().to_text(), text);
    }
    for bad in [
        "",
        "daily",
        "daily 25:00",
        "weekly xyz 09:00",
        "hourly 1:00",
    ] {
        assert_eq!(Schedule::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_daily_one_runs_once_after_its_time() {
    let daily = Schedule::Daily { hour: 9, minute: 0 };
    let before = at(2, 8, 59);
    let after = at(2, 9, 5);
    assert!(!daily.due(None, before));
    assert!(daily.due(None, after));
    // Ya corrió desde las 9:00 de hoy: no se repite.
    assert!(!daily.due(Some(after - 60), after));
    // La vez de ayer no cuenta.
    assert!(daily.due(Some(after - 24 * 3600), after));
    assert!(!Schedule::Manual.due(None, after));
}

#[test]
fn a_weekly_one_only_runs_its_day() {
    let weekly = Schedule::Weekly {
        day: 0,
        hour: 9,
        minute: 0,
    };
    assert!(weekly.due(None, at(0, 10, 0)));
    assert!(!weekly.due(None, at(1, 10, 0)));
    assert!(!weekly.due(None, at(0, 8, 0)));
}

#[test]
fn files_keep_the_name_agent_schedule_and_task() {
    let mut auto = Automation::new("claude");
    auto.id = "buscar".into();
    auto.name = "Buscar errores".into();
    auto.schedule = Schedule::Weekly {
        day: 0,
        hour: 9,
        minute: 0,
    };
    auto.enabled = false;
    auto.prompt = "Explora el código.\nInforma.".into();
    let read = Automation::parse("buscar", &auto.render()).unwrap();
    assert_eq!(read, auto);
    // Sin tarea o con un horario que no vale, no se entiende.
    assert!(Automation::parse("x", "---\nname: x\n---\n").is_none());
    assert!(Automation::parse("x", "---\nschedule: pronto\n---\nhaz algo").is_none());
    assert!(Automation::parse("x", "sin cabecera").is_none());
}

#[test]
fn saving_never_overwrites_another_one() {
    let project = std::env::temp_dir().join(format!("tutti-auto-{}", std::process::id()));
    let mut auto = Automation::new("opencode");
    auto.name = "Revisar PRs".into();
    auto.prompt = "Revisa los PRs.".into();
    assert_eq!(save(&project, &auto).unwrap(), "revisar-prs");
    assert_eq!(save(&project, &auto).unwrap(), "revisar-prs-2");
    assert_eq!(list(&project).len(), 2);
    // Una existente se actualiza en su sitio.
    let mut first = list(&project).remove(0);
    first.prompt = "Otra cosa.".into();
    assert_eq!(save(&project, &first).unwrap(), first.id);
    assert_eq!(list(&project).len(), 2);
    assert!(save(&project, &Automation::new("opencode")).is_err());
    std::fs::remove_dir_all(project).unwrap();
}

#[test]
fn importing_copies_only_automation_files() {
    let base = std::env::temp_dir().join(format!("tutti-auto-import-{}", std::process::id()));
    let project = base.join("project");
    std::fs::create_dir_all(&base).unwrap();
    let file = base.join("diaria.automation.md");
    std::fs::write(
        &file,
        "---\nname: Diaria\nschedule: daily 08:00\n---\nResume el día.",
    )
    .unwrap();
    assert_eq!(import(&project, &file).unwrap(), "diaria");
    assert_eq!(list(&project)[0].name, "Diaria");
    let other = base.join("notas.md");
    std::fs::write(&other, "hola").unwrap();
    assert!(import(&project, &other).is_err());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn there_are_three_templates_with_a_schedule() {
    let list = templates("claude");
    assert_eq!(list.len(), 3);
    assert!(list.iter().all(|t| t.automation.agent == "claude"));
    assert!(
        list.iter()
            .all(|t| t.automation.schedule != Schedule::Manual)
    );
}
