use super::*;

#[test]
fn arrows_wrap_around_the_list() {
    let keys = |down, up| Keys {
        down,
        up,
        enter: false,
    };
    assert_eq!(keys(true, false).step(2, 3), 0);
    assert_eq!(keys(false, true).step(0, 3), 2);
    assert_eq!(keys(false, false).step(1, 3), 1);
    assert_eq!(keys(true, false).step(0, 0), 0);
}
