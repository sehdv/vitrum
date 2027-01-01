//! `GlassStepper` tells the limits and the step it uses.

use vitrum::KeyCode;
use vitrum::components::{GlassStepper, PointerEvent, UiRect};

const LO: i32 = i32::MIN;
const HI: i32 = i32::MAX;
const BOUNDS: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 100.0,
    height: 32.0,
};
const MINUS: PointerEvent = PointerEvent::Down { x: 20.0, y: 16.0 };
const PLUS: PointerEvent = PointerEvent::Down { x: 80.0, y: 16.0 };

/// (initial, min, max, step_by) and the (min, max, step_by) then in use.
type Case = ((i32, i32, i32, i32), (i32, i32, i32));

const CASES: &[Case] = &[
    ((5, 0, 100, 3), (0, 100, 3)),
    ((5, 100, 0, 3), (0, 100, 3)),
    ((0, 7, 7, 1), (7, 7, 1)),
    ((-50, -90, -10, 4), (-90, -10, 4)),
    ((999, 0, 10, 1), (0, 10, 1)),
    ((-999, 0, 10, 1), (0, 10, 1)),
    ((5, 0, 10, 0), (0, 10, 1)),
    ((5, 0, 10, -5), (0, 10, 1)),
    ((5, 0, 10, LO), (0, 10, 1)),
    ((5, 0, 10, HI), (0, 10, HI)),
    ((0, LO, HI, 1), (LO, HI, 1)),
    ((HI, HI, LO, HI), (LO, HI, HI)),
    ((LO, LO, HI, HI), (LO, HI, HI)),
];

fn build(bounds: UiRect, (initial, min, max, step_by): (i32, i32, i32, i32)) -> GlassStepper {
    GlassStepper::new(bounds, initial, min, max, step_by)
}

fn read(st: &GlassStepper) -> (i32, i32, i32) {
    (st.min(), st.max(), st.step_by())
}

#[test]
fn getters_give_what_new_stored() {
    for &(args, want) in CASES {
        assert_eq!(read(&build(BOUNDS, args)), want, "{args:?}");
    }
}

#[test]
fn keys_and_clicks_move_by_the_getters() {
    for &(args, _) in CASES {
        let fresh = build(BOUNDS, args);
        let (min, max, by) = read(&fresh);
        let (value, by) = (i64::from(fresh.value()), i64::from(by));
        let clamped = |n: i64| n.clamp(i64::from(min), i64::from(max));
        let after = |act: &dyn Fn(&mut GlassStepper)| {
            let mut st = fresh.clone();
            act(&mut st);
            i64::from(st.value())
        };
        for (key, want) in [
            (KeyCode::Home, i64::from(min)),
            (KeyCode::End, i64::from(max)),
            (KeyCode::Up, clamped(value + by)),
            (KeyCode::Down, clamped(value - by)),
            (KeyCode::PageUp, clamped(value + 10 * by)),
            (KeyCode::PageDown, clamped(value - 10 * by)),
        ] {
            let got = after(&|st| {
                st.on_key(key);
            });
            assert_eq!(got, want, "{args:?} {key:?}");
        }
        for (click, want) in [(PLUS, clamped(value + by)), (MINUS, clamped(value - by))] {
            let got = after(&|st| {
                st.on_pointer(click);
            });
            assert_eq!(got, want, "{args:?} {click:?}");
        }
    }
}

#[test]
fn use_and_hostile_input_leave_the_getters_alone() {
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX];
    let mut events = vec![
        MINUS,
        PLUS,
        PointerEvent::Down { x: -5.0, y: -5.0 },
        PointerEvent::Move { x: 1.0, y: 1.0 },
        PointerEvent::Up { x: 1.0, y: 1.0 },
        PointerEvent::Leave,
    ];
    let mut bounds = vec![BOUNDS];
    for n in bad {
        events.push(PointerEvent::Down { x: n, y: 16.0 });
        events.push(PointerEvent::Down { x: 80.0, y: n });
        bounds.push(UiRect { x: n, ..BOUNDS });
        bounds.push(UiRect { width: n, ..BOUNDS });
        bounds.push(UiRect {
            height: n,
            ..BOUNDS
        });
        // Not width and height at once: `UiRect::hit_test` panics when both are NaN.
        bounds.push(UiRect {
            x: n,
            y: n,
            width: n,
            ..BOUNDS
        });
    }
    let keys = [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Home,
        KeyCode::End,
    ];
    for &(args, want) in CASES {
        for &rect in &bounds {
            let mut st = build(rect, args);
            let check = |st: &GlassStepper| {
                assert_eq!(read(st), want, "{args:?} {rect:?}");
                assert!((want.0..=want.1).contains(&st.value()), "{args:?} {rect:?}");
            };
            check(&st);
            for &event in &events {
                st.on_pointer(event);
                check(&st);
            }
            for key in keys {
                st.on_key(key);
                check(&st);
            }
            for dt in [0.0, -1.0, 0.016, 10.0].into_iter().chain(bad) {
                st.step(dt);
                check(&st);
            }
        }
    }
}
