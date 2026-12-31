//! `GlassFab::action_count` gives the number of actions the control uses.

use vitrum::KeyCode;
use vitrum::components::{GlassFab, PointerEvent};

const SIZE: f32 = 48.0;
/// Requested count and the count the control keeps.
const COUNTS: [(usize, usize); 7] = [
    (0, 1),
    (1, 1),
    (2, 2),
    (5, 5),
    (6, 6),
    (7, 6),
    (usize::MAX, 6),
];

fn click_slot(fab: &mut GlassFab, slot: usize) -> Option<usize> {
    let y = 300.0 - SIZE - (slot as f32 + 1.0) * (SIZE + 8.0) + 0.5 * SIZE;
    fab.on_pointer(PointerEvent::Down { x: 100.0, y })
}

#[test]
fn keys_pointer_and_shape_use_the_reported_count() {
    for (requested, count) in COUNTS {
        let mut fab = GlassFab::new(100.0, 300.0, SIZE, requested);
        assert_eq!(fab.action_count(), count, "requested {requested}");

        fab.on_key(KeyCode::Enter);
        fab.on_key(KeyCode::End);
        assert_eq!(fab.highlighted(), Some(fab.action_count() - 1));
        fab.on_key(KeyCode::Up);
        assert_eq!(fab.highlighted(), Some(0));
        fab.on_key(KeyCode::Down);
        assert_eq!(fab.highlighted(), Some(count - 1));

        for _ in 0..600 {
            fab.step(1.0 / 60.0);
        }
        let height = SIZE + count as f32 * (SIZE + 8.0);
        assert!(
            (fab.lens_spec().height - height).abs() < 0.5,
            "requested {requested}"
        );

        assert_eq!(click_slot(&mut fab, count - 1), Some(count - 1));
        fab.toggle();
        assert_eq!(click_slot(&mut fab, count), None, "no slot past the end");
        assert_eq!(fab.action_count(), count);
    }
}

#[test]
fn count_survives_hostile_input() {
    for (requested, count) in COUNTS {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, f32::MAX] {
            let mut fab = GlassFab::new(bad, bad, bad, requested);
            assert_eq!(fab.action_count(), count);
            fab.toggle();
            fab.step(bad);
            fab.on_pointer(PointerEvent::Down { x: bad, y: bad });
            for key in [
                KeyCode::Home,
                KeyCode::Down,
                KeyCode::Escape,
                KeyCode::Space,
            ] {
                fab.on_key(key);
                assert_eq!(
                    fab.action_count(),
                    count,
                    "requested {requested}, input {bad}"
                );
            }
        }
    }
}
