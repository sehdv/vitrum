//! The navbar tells the item count that its own controls use.

use vitrum::KeyCode;
use vitrum::components::{GlassNavbar, PointerEvent, UiRect};

#[test]
fn count_matches_what_the_controls_use() {
    let many = [40.0_f32; 100];
    // (widths, item count used): an empty list still makes one item.
    let cases: [(&[f32], usize); 6] = [
        (&[], 1),
        (&[60.0], 1),
        (&[60.0, 120.0, 80.0], 3),
        (&[f32::NAN, f32::INFINITY, -1.0, 0.0], 4),
        (&[f32::MAX, f32::MAX], 2),
        (&many, 100),
    ];
    for (widths, count) in cases {
        for active in [0, count - 1, count, usize::MAX] {
            let bounds = UiRect::new(0.0, 0.0, 400.0, 48.0);
            let mut n = GlassNavbar::from_widths(bounds, widths, f32::NAN, active);
            let case = format!("{widths:?} active {active}");
            assert_eq!(n.count(), count, "new: {case}");
            assert_eq!(n.active(), active.min(count - 1), "clamp: {case}");

            n.set_active(usize::MAX);
            assert_eq!(n.active(), n.count() - 1, "set_active: {case}");

            // Right from the last item wraps, Left from the first goes to the last.
            if count > 1 {
                assert_eq!(n.on_key(KeyCode::Right), Some(0), "wrap right: {case}");
                assert_eq!(
                    n.on_key(KeyCode::Left),
                    Some(count - 1),
                    "wrap left: {case}"
                );
            } else {
                assert_eq!(n.on_key(KeyCode::Right), None, "one item: {case}");
            }
            n.on_key(KeyCode::Home);
            n.on_key(KeyCode::End);
            assert_eq!(n.active(), n.count() - 1, "end: {case}");

            for event in [
                PointerEvent::Move { x: 200.0, y: 24.0 },
                PointerEvent::Down {
                    x: f32::NAN,
                    y: f32::MAX,
                },
                PointerEvent::Leave,
            ] {
                n.on_pointer(event);
            }
            n.step(f32::NAN);
            n.step(1.0 / 60.0);
            assert_eq!(n.count(), count, "after input: {case}");
        }
    }
}
