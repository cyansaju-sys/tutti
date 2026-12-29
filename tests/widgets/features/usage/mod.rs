use super::*;

#[test]
fn the_dragged_height_leaves_room_for_both_sections() {
    assert_eq!(clamp_height(300.0, 600.0), 300.0);
    assert_eq!(clamp_height(10.0, 600.0), LEAST_USAGE);
    assert_eq!(clamp_height(900.0, 600.0), 600.0 - LEAST_HISTORY);
    // En una ventana muy baja manda lo mínimo de «Uso».
    assert_eq!(clamp_height(300.0, 80.0), LEAST_USAGE);
}
