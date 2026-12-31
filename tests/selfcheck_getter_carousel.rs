//! `GlassCarousel::page_count` gives the page count the control itself uses.

use vitrum::KeyCode;
use vitrum::components::carousel::GlassCarousel;
use vitrum::components::{PointerEvent, UiRect};

const BOUNDS: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 400.0,
    height: 200.0,
};

/// Checks the getter against the last page the control can reach, then restores the page.
fn check(car: &mut GlassCarousel, count: usize) {
    assert_eq!(car.page_count(), count);
    let at = car.state().0;
    assert!(at < count);
    car.select(usize::MAX);
    assert_eq!(car.state().0, count - 1);
    car.select(at);
}

#[test]
fn new_counts_at_least_one_page() {
    for (given, count) in [
        (0, 1),
        (1, 1),
        (2, 2),
        (7, 7),
        (usize::MAX - 1, usize::MAX - 1),
        (usize::MAX, usize::MAX),
    ] {
        check(&mut GlassCarousel::new(BOUNDS, given), count);
    }
}

#[test]
fn methods_and_keys_keep_the_count() {
    let keys = [
        KeyCode::Right,
        KeyCode::PageDown,
        KeyCode::Left,
        KeyCode::PageUp,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Escape,
    ];
    for count in [1, 2, 5, usize::MAX] {
        let mut car = GlassCarousel::new(BOUNDS, count);
        for index in [0, 1, count - 1, count, usize::MAX] {
            car.select(index);
            check(&mut car, count);
            car.next();
            check(&mut car, count);
            car.prev();
            check(&mut car, count);
        }
        for key in keys {
            car.on_key(key);
            check(&mut car, count);
        }
        for dt in [0.016, 10.0, 0.0, -1.0, f32::NAN, f32::INFINITY] {
            car.step(dt);
            check(&mut car, count);
        }
    }
}

// A pointer press visits every dot, so huge counts are left out here.
#[test]
fn pointer_events_keep_the_count() {
    for count in [1, 2, 5] {
        let mut car = GlassCarousel::new(BOUNDS, count);
        // The last dot is the last page.
        let x = 200.0 - 9.0 * count as f32 + 18.0 * (count - 1) as f32 + 7.0;
        car.on_pointer(PointerEvent::Down { x, y: 189.0 });
        assert_eq!(car.state().0, car.page_count() - 1);
        car.on_pointer(PointerEvent::Leave);
        for x in [350.0, 50.0, -1e30, f32::NAN, f32::INFINITY] {
            for event in [
                PointerEvent::Down { x: 200.0, y: 100.0 },
                PointerEvent::Move { x, y: 100.0 },
                PointerEvent::Up { x, y: 100.0 },
                PointerEvent::Down { x, y: 100.0 },
                PointerEvent::Leave,
            ] {
                car.on_pointer(event);
                car.step(0.016);
                assert_eq!(car.page_count(), count);
            }
            check(&mut car, count);
        }
    }
}
