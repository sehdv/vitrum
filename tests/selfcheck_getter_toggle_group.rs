//! `GlassToggleGroup::count` tells a screen reader how many option nodes to make.

use vitrum::components::toggle_group::GlassToggleGroup;
use vitrum::components::{PointerEvent, UiRect};
use vitrum::{KeyCode, MAX_LENSES};

#[test]
fn count_is_the_number_of_options() {
    let wide = UiRect::new(0.0, 0.0, 300.0, 40.0);
    let empty = UiRect::new(0.0, 0.0, 0.0, 0.0);
    let hostile = UiRect::new(f32::NAN, f32::INFINITY, -300.0, f32::NEG_INFINITY);
    let cases = [
        (0, 1),
        (1, 1),
        (3, 3),
        (MAX_LENSES, MAX_LENSES),
        (MAX_LENSES + 1, MAX_LENSES),
        (usize::MAX, MAX_LENSES),
    ];
    for bounds in [wide, empty, hostile] {
        for (asked, count) in cases {
            let mut group = GlassToggleGroup::new(bounds, asked);
            assert_eq!(group.count(), count, "new {asked} {bounds:?}");

            for key in [
                KeyCode::Space,
                KeyCode::End,
                KeyCode::Right,
                KeyCode::Enter,
                KeyCode::Left,
                KeyCode::Home,
            ] {
                group.on_key(key);
                assert_eq!(group.count(), count, "{key:?} {asked} {bounds:?}");
            }
            for (x, y) in [(5.0, 20.0), (295.0, 20.0), (-50.0, f32::NAN)] {
                group.on_pointer(PointerEvent::Down { x, y });
                group.on_pointer(PointerEvent::Up { x, y });
                assert_eq!(group.count(), count, "pointer {x} {asked} {bounds:?}");
            }
            group.set_on(usize::MAX, true);
            group.set_on(0, true);
            group.step(f32::NAN);
            group.step(0.016);
            assert_eq!(group.count(), count, "after {asked} {bounds:?}");
        }
    }
}
