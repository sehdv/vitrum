//! Keyboard use of `GlassCheckbox`: Space acts as a pointer release inside the box.

use vitrum::KeyCode;
use vitrum::components::{GlassCheckbox, PointerEvent, UiRect};

const UP: PointerEvent = PointerEvent::Up { x: 10.0, y: 10.0 };

const OTHER_KEYS: [KeyCode; 15] = [
    KeyCode::Char(' '),
    KeyCode::Char('x'),
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Backspace,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
];

fn boxed(checked: bool) -> GlassCheckbox {
    GlassCheckbox::new(UiRect::new(0.0, 0.0, 22.0, 22.0), checked)
}

/// Everything observable, including the private spring.
fn snapshot(cb: &GlassCheckbox) -> String {
    format!("{cb:?} {:?}", cb.lens_spec())
}

/// Steps both until they settle; they must agree at every frame.
fn settle_together(key: &mut GlassCheckbox, pointer: &mut GlassCheckbox) {
    for _ in 0..2000 {
        let moving = key.step(1.0 / 120.0);
        assert_eq!(moving, pointer.step(1.0 / 120.0));
        assert_eq!(snapshot(key), snapshot(pointer));
        if !moving {
            return;
        }
    }
    panic!("the fill spring never settled");
}

#[test]
fn space_matches_the_pointer_release() {
    // (start, frames run between the first and the second press)
    for (start, frames) in [(false, 0), (true, 0), (false, 3), (true, 3), (false, 500)] {
        let (mut key, mut pointer) = (boxed(start), boxed(start));
        assert!(key.on_key(KeyCode::Space));
        assert!(pointer.on_pointer(UP));
        assert_eq!(key.is_checked(), !start);
        assert_eq!(snapshot(&key), snapshot(&pointer));
        for _ in 0..frames {
            assert_eq!(key.step(1.0 / 120.0), pointer.step(1.0 / 120.0));
        }
        assert!(key.on_key(KeyCode::Space));
        assert!(pointer.on_pointer(UP));
        assert_eq!(key.is_checked(), start);
        settle_together(&mut key, &mut pointer);
    }
}

#[test]
fn other_keys_change_nothing() {
    for (start, mid_flight) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut cb = boxed(start);
        if mid_flight {
            cb.toggle();
            cb.step(1.0 / 120.0);
        }
        for key in OTHER_KEYS {
            let before = snapshot(&cb);
            assert!(!cb.on_key(key), "{key:?}");
            assert_eq!(snapshot(&cb), before, "{key:?}");
        }
    }
}

#[test]
fn space_ignores_odd_bounds() {
    for side in [0.0, -22.0, f32::NAN, f32::INFINITY] {
        let mut cb = GlassCheckbox::new(UiRect::new(side, side, side, side), false);
        assert!(cb.on_key(KeyCode::Space), "{side}");
        assert!(cb.is_checked(), "{side}");
        cb.step(1.0 / 120.0);
        assert!(!cb.on_key(KeyCode::Enter), "{side}");
        assert!(cb.is_checked(), "{side}");
    }
}

#[test]
fn no_character_toggles() {
    let mut cb = boxed(false);
    let before = snapshot(&cb);
    let mut tried = 0;
    for c in '\0'..=char::MAX {
        assert!(!cb.on_key(KeyCode::Char(c)), "{c:?}");
        assert!(!cb.is_checked(), "{c:?}");
        tried += 1;
    }
    assert_eq!(tried, 0x11_0000 - 0x800);
    assert_eq!(snapshot(&cb), before);
}

/// Long mixes of keys, pointer events and frames: the keyed box must never
/// drift from a twin that only ever sees the pointer.
#[test]
fn mixed_input_matches_the_pointer_twin() {
    let outside = PointerEvent::Up { x: 500.0, y: 500.0 };
    let mut presses = 0;
    for seed in 1..=200_u32 {
        let (mut key, mut pointer) = (boxed(seed % 2 == 0), boxed(seed % 2 == 0));
        let mut state = seed;
        for turn in 0..300 {
            // xorshift32
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            match state % 6 {
                0 => {
                    assert!(key.on_key(KeyCode::Space));
                    assert!(pointer.on_pointer(UP));
                    presses += 1;
                }
                1 => assert!(!key.on_key(OTHER_KEYS[turn % OTHER_KEYS.len()])),
                2 => assert_eq!(key.on_pointer(UP), pointer.on_pointer(UP)),
                3 => assert_eq!(key.on_pointer(outside), pointer.on_pointer(outside)),
                _ => assert_eq!(key.step(1.0 / 120.0), pointer.step(1.0 / 120.0)),
            }
            assert_eq!(
                snapshot(&key),
                snapshot(&pointer),
                "seed {seed}, turn {turn}"
            );
        }
        settle_together(&mut key, &mut pointer);
    }
    assert!(presses > 5000, "{presses}");
}
