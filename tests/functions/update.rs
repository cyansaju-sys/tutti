use serde_json::json;

use super::*;

#[test]
fn only_a_newer_published_release_is_offered() {
    let releases = json!([
        { "tag_name": "v1.5.12" },
        { "tag_name": "v1.9.0" },
        { "tag_name": "v1.10.0" },
        { "tag_name": "v2.0.0", "draft": true },
        { "tag_name": "v3.0.0", "prerelease": true },
    ]);
    let offer = offered(&releases, "1.6.0").unwrap();
    assert_eq!(offer.version, "1.10.0");
    assert!(offer.page.ends_with("/releases/tag/v1.10.0"));
    assert_eq!(offered(&releases, "1.10.0"), None);
    assert_eq!(offered(&json!({ "message": "rate limit" }), "1.6.0"), None);
}
