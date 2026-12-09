use super::*;

#[test]
fn the_bar_never_leaves_the_chat() {
    let size = vec2(36.0, 140.0);
    let area = vec2(500.0, 400.0);
    assert_eq!(clamp(vec2(-20.0, 900.0), size, area), vec2(4.0, 256.0));
    // Ni en un panel más pequeño que ella.
    assert_eq!(
        clamp(vec2(50.0, 50.0), size, vec2(10.0, 10.0)),
        vec2(4.0, 4.0)
    );
}
