use super::*;

#[test]
fn a_session_survives_a_round_trip_and_garbage_is_empty() {
    let session = Session {
        files: vec!["/p/a".into(), "/p/b".into()],
        active: Some("/p/b".into()),
    };
    assert_eq!(parse(&text(&session)), session);
    assert_eq!(parse("nada"), Session::default());
}
