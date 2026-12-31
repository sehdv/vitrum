//! `GlassSegmentedTabs::tab_count` gives the count the control itself works with.

use vitrum::KeyCode;
use vitrum::components::{GlassSegmentedTabs, PointerEvent, UiRect};

const BOUNDS: UiRect = UiRect {
    x: 10.0,
    y: 20.0,
    width: 300.0,
    height: 44.0,
};

#[test]
fn count_is_the_one_used_by_new_and_every_input() {
    // (given to new, expected count)
    let counts = [
        (0, 1),
        (1, 1),
        (2, 2),
        (3, 3),
        (7, 7),
        (usize::MAX, usize::MAX),
    ];
    let keys = [
        KeyCode::End,
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Up,
        KeyCode::Home,
    ];
    for (given, count) in counts {
        for initial in [0, 1, given, usize::MAX] {
            let case = format!("count {given}, initial {initial}");
            let mut tabs = GlassSegmentedTabs::new(BOUNDS, given, initial);
            assert_eq!(tabs.tab_count(), count, "{case}");
            assert_eq!(tabs.selected(), initial.min(count - 1), "{case}");

            tabs.select(usize::MAX);
            assert_eq!(tabs.selected(), tabs.tab_count() - 1, "{case}");
            tabs.select(0);
            for key in keys {
                tabs.on_key(key);
                assert!(tabs.selected() < tabs.tab_count(), "{case}");
                assert_eq!(tabs.tab_count(), count, "{case}");
            }
            tabs.on_key(KeyCode::End);
            assert_eq!(tabs.selected(), count - 1, "{case}");

            for x in [f32::MIN, f32::NAN, 0.0, 11.0, 160.0, 309.0, f32::MAX] {
                let y = 42.0;
                tabs.on_pointer(PointerEvent::Move { x, y });
                assert!(tabs.hovered().is_none_or(|i| i < count), "{case}");
                tabs.on_pointer(PointerEvent::Down { x, y });
                tabs.on_pointer(PointerEvent::Up { x, y });
                assert!(tabs.selected() < count, "{case}");
            }
            tabs.on_pointer(PointerEvent::Leave);
            assert_eq!(tabs.tab_count(), count, "{case}");
        }
    }
}

#[test]
fn each_of_the_counted_segments_can_be_clicked() {
    for given in [0_u8, 1, 2, 3, 7, 12] {
        let mut tabs = GlassSegmentedTabs::new(BOUNDS, usize::from(given), 0);
        let count = u8::try_from(tabs.tab_count()).expect("small count");
        let segment = BOUNDS.width / f32::from(count);
        for index in (0..count).rev() {
            tabs.on_pointer(PointerEvent::Down {
                x: BOUNDS.x + segment * (f32::from(index) + 0.5),
                y: 42.0,
            });
            assert_eq!(tabs.selected(), usize::from(index), "count {given}");
        }
    }
}
