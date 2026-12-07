use serde_json::json;

use super::*;

#[test]
fn only_a_newer_published_release_is_offered() {
    let releases = json!([
        { "tag_name": "v1.5.12" },
        { "tag_name": "v1.9.0" },
        { "tag_name": "v1.10.0", "assets": [
            { "name": "install.sh", "browser_download_url": "u/sh", "size": 1 },
            { "name": "Tutti.AppImage", "browser_download_url": "u/app", "size": 4,
              "digest": "sha256:ab" },
        ] },
        { "tag_name": "v2.0.0", "draft": true },
        { "tag_name": "v3.0.0", "prerelease": true },
    ]);
    let offer = offered(&releases, "1.6.0").unwrap();
    assert_eq!(offer.version, "1.10.0");
    assert_eq!(offer.asset.unwrap().url, "u/app");
    assert_eq!(offered(&releases, "1.10.0"), None);
    assert_eq!(offered(&json!({ "message": "rate limit" }), "1.6.0"), None);
}

#[test]
fn a_release_without_hash_is_not_installable() {
    let releases = json!([{ "tag_name": "v2.0.0", "assets": [
        { "name": "Tutti.AppImage", "browser_download_url": "u/app", "size": 4 },
    ] }]);
    assert_eq!(offered(&releases, "1.6.0").unwrap().asset, None);
}

#[test]
fn the_current_file_is_only_replaced_when_the_hash_matches() {
    let dir = std::env::temp_dir().join(format!("tutti-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("Tutti.AppImage");
    std::fs::write(&target, "old").unwrap();
    let asset = |sha256: String| Asset {
        url: String::new(),
        size: 3,
        sha256,
    };

    let wrong = replace(&b"new"[..], &target, &asset("00".into()), |_| {});
    assert!(wrong.is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
    assert!(!dir.join("Tutti.AppImage.new").exists());

    let good = hex(ring::digest::digest(&ring::digest::SHA256, b"new").as_ref());
    replace(&b"new"[..], &target, &asset(good), |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn asking_by_hand_always_gets_an_answer() {
    let mut updater = Updater::default();
    let mut ask = |result| {
        updater.sender.send(Message::Asked(result)).unwrap();
        updater.poll();
        updater.take_answer()
    };
    let offer = Offer {
        version: "9.0.0".into(),
        page: String::new(),
        asset: None,
    };
    assert_eq!(ask(Ok(None)), Some(Answer::UpToDate));
    assert_eq!(ask(Ok(Some(offer))), Some(Answer::Found("9.0.0".into())));
    // Sin red se conserva lo que ya se sabía.
    assert_eq!(ask(Err(())), Some(Answer::Failed));
    assert!(matches!(updater.state, State::Available(_)));
}
