use super::*;
use eframe::egui::vec2;

fn with(n: u32) -> Layout {
    let mut layout = Layout::default();
    (1..=n).for_each(|id| layout.open(id));
    layout
}

#[test]
fn the_seventh_agent_starts_another_group() {
    assert_eq!(with(3).visible(), [1, 2, 3]);
    let mut groups = Groups::default();
    (1..=7).for_each(|id| groups.open(id));
    assert_eq!((groups.len(), groups.index()), (2, 1));
    assert_eq!(groups.layout().visible(), [7]);
    assert_eq!(groups.neighbour(true), Some(1));
    groups.focus(2);
    assert_eq!((groups.index(), groups.layout().visible().len()), (0, 6));
    // Con el primero lleno, el siguiente va al que tiene sitio.
    groups.open(8);
    assert_eq!(groups.layout().visible(), [7, 8]);
    groups.close(7);
    groups.close(8);
    assert_eq!((groups.len(), groups.index()), (1, 0));
    (1..=6).for_each(|id| groups.close(id));
    assert_eq!((groups.len(), groups.layout().current()), (1, None));
}

#[test]
fn splitting_leaves_slots_that_can_be_closed() {
    let mut layout = with(2);
    layout.show_many(4);
    assert_eq!((layout.visible().len(), layout.slots()), (2, 2));
    layout.open(3);
    assert_eq!((layout.visible().len(), layout.slots()), (3, 1));
    assert!(layout.close_slot());
    assert!(!layout.close_slot());
    layout.close(3);
    assert_eq!((layout.visible(), layout.slots()), (vec![1, 2], 0));
    layout.show_many(1);
    assert_eq!(layout.visible().len(), 1);
    layout.show_many(99);
    assert_eq!(layout.slots(), 4);
}

#[test]
fn the_last_row_takes_the_whole_width() {
    let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0));
    let sizes = |n| -> Vec<(f32, f32)> {
        grid(area, n, 0.0)
            .iter()
            .map(|r| (r.width(), r.height()))
            .collect()
    };
    assert_eq!(sizes(3), [(200.0, 400.0); 3]);
    assert_eq!(sizes(4), [(300.0, 200.0); 4]);
    assert_eq!(
        sizes(5)[2..],
        [(200.0, 200.0), (300.0, 200.0), (300.0, 200.0)]
    );
    assert_eq!(sizes(6), [(200.0, 200.0); 6]);
}
