use super::*;

#[test]
fn a_big_image_shrinks_to_fit_and_a_small_one_keeps_its_size() {
    let room = vec2(800.0, 600.0);
    assert_eq!(fitted((1600, 600), room), vec2(800.0, 300.0));
    assert_eq!(fitted((600, 1200), room), vec2(300.0, 600.0));
    assert_eq!(fitted((40, 30), room), vec2(40.0, 30.0));
}
