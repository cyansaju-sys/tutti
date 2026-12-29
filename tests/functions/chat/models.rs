use super::*;

fn model(value: &str) -> Model {
    Model {
        value: value.to_owned(),
        name: value.to_owned(),
        description: String::new(),
        efforts: Vec::new(),
        thinking: false,
    }
}

#[test]
fn providers_are_named_for_people() {
    assert_eq!(provider_name("nvidia"), "Nvidia");
    assert_eq!(provider_name("github-copilot"), "GitHub Copilot");
    assert_eq!(provider_name("opencode"), "OpenCode");
}

#[test]
fn recent_models_come_first_and_stay_under_their_provider() {
    let models = [model("a/1"), model("b/2")];
    let recent = ["b/2".to_owned(), "gone/3".to_owned()];
    assert_eq!(rows(&models, &recent), [(true, 1), (false, 0), (false, 1)]);
}

#[test]
fn the_last_chosen_and_the_previous_one_are_remembered() {
    let recent = ["c".to_owned(), "b".to_owned(), "a".to_owned()];
    assert_eq!(remember(&recent, "c", "a"), ["a", "c", "b"]);
    assert_eq!(remember(&[], "", "a"), ["a"]);
}
