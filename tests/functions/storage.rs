use super::*;
use std::path::Path;

#[test]
fn removing_a_recent_project_keeps_the_other_settings() {
    let mut map: Map =
        serde_json::from_str(r#"{"project":"/a","recent_projects":["/a","/b"],"otra":1}"#).unwrap();
    drop_recent(&mut map, Path::new("/b"));
    assert_eq!(map["recent_projects"], serde_json::json!(["/a"]));
    assert_eq!(map["project"], "/a");
    assert_eq!(map["otra"], 1);
}
