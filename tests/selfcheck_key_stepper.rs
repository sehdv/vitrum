//! Keyboard operation of `GlassStepper`.

use vitrum::KeyCode;
use vitrum::components::{GlassStepper, PointerEvent, UiRect};

const MINUS: PointerEvent = PointerEvent::Down { x: 20.0, y: 16.0 };
const PLUS: PointerEvent = PointerEvent::Down { x: 80.0, y: 16.0 };

fn stepper(initial: i32, min: i32, max: i32, step_by: i32) -> GlassStepper {
    GlassStepper::new(
        UiRect::new(0.0, 0.0, 100.0, 32.0),
        initial,
        min,
        max,
        step_by,
    )
}

/// X of the lit half after one frame, if any.
fn lit(st: &mut GlassStepper) -> Option<f32> {
    st.step(0.016);
    st.active_lens().map(|l| l.x)
}

#[test]
fn keys_move_the_value_and_light_the_side() {
    use KeyCode::{Down, End, Home, Left, PageDown, PageUp, Right, Up};
    const LO: i32 = i32::MIN;
    const HI: i32 = i32::MAX;
    // (initial, min, max, step_by, key, expected)
    let table = [
        (5, 0, 10, 3, Up, Some(8)),
        (5, 0, 10, 3, Right, Some(8)),
        (5, 0, 10, 3, Down, Some(2)),
        (5, 0, 10, 3, Left, Some(2)),
        (9, 0, 10, 3, Up, Some(10)),
        (1, 0, 10, 3, Left, Some(0)),
        (5, 0, 10, 3, Home, Some(0)),
        (5, 0, 10, 3, End, Some(10)),
        (50, 0, 100, 2, PageUp, Some(70)),
        (50, 0, 100, 2, PageDown, Some(30)),
        (5, 0, 10, 3, PageUp, Some(10)),
        (5, 0, 10, 3, PageDown, Some(0)),
        (-5, -10, -1, 2, Up, Some(-3)),
        (5, 10, 0, 1, End, Some(10)),
        (5, 0, 10, 0, Up, Some(6)),
        (0, LO, HI, HI, PageUp, Some(HI)),
        (-2, LO, HI, HI, PageDown, Some(LO)),
        (HI - 1, LO, HI, 5, Up, Some(HI)),
        (LO + 1, LO, HI, 5, Down, Some(LO)),
        (10, 0, 10, 3, Up, None),
        (10, 0, 10, 3, Right, None),
        (10, 0, 10, 3, End, None),
        (10, 0, 10, 3, PageUp, None),
        (0, 0, 10, 3, Down, None),
        (0, 0, 10, 3, Left, None),
        (0, 0, 10, 3, Home, None),
        (0, 0, 10, 3, PageDown, None),
        (4, 4, 4, 1, Up, None),
        (4, 4, 4, 1, Home, None),
    ];
    for (initial, min, max, step_by, key, expected) in table {
        let case = format!("{initial} in {min}..{max} by {step_by}, {key:?}");
        let mut st = stepper(initial, min, max, step_by);
        let before = st.value();
        assert_eq!(st.on_key(key), expected, "{case}");
        assert_eq!(st.value(), expected.unwrap_or(before), "{case}");
        let side = expected.map(|v| if v < before { 0.0 } else { 50.0 });
        assert_eq!(lit(&mut st), side, "{case}");
    }
}

#[test]
fn arrow_keys_match_the_pointer_twin() {
    for (key, click) in [(KeyCode::Up, PLUS), (KeyCode::Down, MINUS)] {
        let mut keyed = stepper(5, 0, 10, 3);
        let mut clicked = keyed.clone();
        assert_eq!(keyed.on_key(key), clicked.on_pointer(click));
        for _ in 0..5 {
            assert_eq!(keyed.step(0.016), clicked.step(0.016));
            assert_eq!(keyed.active_lens(), clicked.active_lens());
        }
    }
}

#[test]
fn other_keys_do_nothing() {
    use KeyCode::{Backspace, Char, Delete, Enter, Escape, Space, Tab};
    for key in [
        Tab,
        Enter,
        Space,
        Escape,
        Backspace,
        Delete,
        Char('+'),
        Char('-'),
    ] {
        let mut st = stepper(5, 0, 10, 1);
        assert_eq!(st.on_key(key), None, "{key:?}");
        assert_eq!(st.value(), 5, "{key:?}");
        assert!(!st.step(0.016), "{key:?}");
        assert_eq!(st.active_lens(), None, "{key:?}");
    }
}

#[test]
fn key_pulse_releases_itself() {
    let mut st = stepper(5, 0, 10, 1);
    st.on_key(KeyCode::Up);
    for dt in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        st.step(dt);
    }
    st.step(0.10);
    assert!(st.active_lens().is_some());
    assert!(st.step(0.05), "still settling after release");
    assert_eq!(st.active_lens(), None);
    for _ in 0..200 {
        st.step(0.016);
    }
    assert!(!st.step(0.016));
}

#[test]
fn a_repeated_key_restarts_the_pulse() {
    let mut st = stepper(5, 0, 10, 1);
    st.on_key(KeyCode::Up);
    st.step(0.10);
    st.on_key(KeyCode::Up);
    st.step(0.10);
    assert!(st.active_lens().is_some());
    st.step(0.05);
    assert_eq!(st.active_lens(), None);
}

#[test]
fn pointer_takes_over_the_pulse() {
    // A press held after a key stays lit.
    let mut st = stepper(5, 0, 10, 1);
    st.on_key(KeyCode::Up);
    st.on_pointer(MINUS);
    st.step(0.5);
    st.step(0.016);
    assert_eq!(st.active_lens().map(|l| l.x), Some(0.0));
    // Up and Leave end a key pulse at once.
    for release in [PointerEvent::Up { x: 0.0, y: 0.0 }, PointerEvent::Leave] {
        st.on_key(KeyCode::Up);
        st.on_pointer(release);
        assert_eq!(lit(&mut st), None);
    }
}

/// Every key against bounds and step sizes up to the whole `i32` range, with the
/// expected value worked out in `i128`, where nothing can overflow.
#[test]
fn every_key_matches_wide_arithmetic() {
    use KeyCode::{Down, End, Home, Left, PageDown, PageUp, Right, Up};
    const POINTS: [i32; 9] = [
        i32::MIN,
        i32::MIN + 1,
        -100,
        -1,
        0,
        1,
        100,
        i32::MAX - 1,
        i32::MAX,
    ];
    const STEPS: [i32; 8] = [i32::MIN, -3, 0, 1, 7, 300_000_000, i32::MAX - 1, i32::MAX];
    let keys = [Up, Right, Down, Left, Home, End, PageUp, PageDown];
    let mut cases = 0;
    for initial in POINTS {
        for min in POINTS {
            for max in POINTS {
                for step_by in STEPS {
                    for key in keys {
                        let (lo, hi) = (i128::from(min.min(max)), i128::from(min.max(max)));
                        let value = i128::from(initial).clamp(lo, hi);
                        let step = i128::from(step_by.max(1));
                        let want = match key {
                            Up | Right => value + step,
                            Down | Left => value - step,
                            PageUp => value + 10 * step,
                            PageDown => value - 10 * step,
                            Home => lo,
                            _ => hi,
                        }
                        .clamp(lo, hi);
                        let case = format!("{initial} in {min}..{max} by {step_by}, {key:?}");
                        let mut st = stepper(initial, min, max, step_by);
                        let got = st.on_key(key);
                        assert_eq!(i128::from(st.value()), want, "{case}");
                        assert_eq!(
                            got.map(i128::from),
                            (want != value).then_some(want),
                            "{case}"
                        );
                        let side = got.map(|_| if want < value { 0.0 } else { 50.0 });
                        assert_eq!(lit(&mut st), side, "{case}");
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 9 * 9 * 9 * 8 * 8);
}

#[test]
fn a_held_press_outlasts_any_key() {
    use KeyCode::{Down, End, Home, Up};
    // Held minus at 5, held plus at 5, held minus already at the minimum.
    for (initial, press, x) in [(5, MINUS, 0.0), (5, PLUS, 50.0), (0, MINUS, 0.0)] {
        for key in [Up, Down, Home, End] {
            let case = format!("{initial}, {press:?}, {key:?}");
            let mut st = stepper(initial, 0, 10, 1);
            st.on_pointer(press);
            st.on_key(key);
            for _ in 0..30 {
                st.step(0.016);
                assert_eq!(st.active_lens().map(|l| l.x), Some(x), "{case}");
            }
            st.on_pointer(PointerEvent::Leave);
            assert_eq!(st.active_lens(), None, "{case}");
        }
    }
}

#[test]
fn any_frame_rate_ends_the_pulse_on_time() {
    let mut cases = 0;
    for dt in [
        0.001_f32,
        0.004,
        1.0 / 144.0,
        0.016,
        1.0 / 30.0,
        0.05,
        0.119,
    ] {
        let mut st = stepper(5, 0, 10, 1);
        st.on_key(KeyCode::Up);
        let mut time = 0.0;
        while st.step(dt) {
            time += dt;
            assert!(time < 2.0, "dt {dt}: never settles");
            if time < 0.119 {
                assert!(
                    st.active_lens().is_some() || time < 0.006,
                    "dt {dt} at {time}"
                );
            } else if time > 0.121 + dt {
                assert_eq!(st.active_lens(), None, "dt {dt} at {time}");
            }
        }
        assert!(time > 0.119 - dt, "dt {dt}: stopped early at {time}");
        assert_eq!(st.active_lens(), None, "dt {dt}");
        cases += 1;
    }
    assert_eq!(cases, 7);
}

/// A key at a bound, or an unused key, must not disturb a pulse already running.
#[test]
fn a_dead_key_leaves_a_running_pulse_alone() {
    for dead in [KeyCode::End, KeyCode::Up, KeyCode::Tab, KeyCode::Enter] {
        let mut st = stepper(9, 0, 10, 1);
        st.on_key(KeyCode::Up);
        st.step(0.08);
        let mut twin = st.clone();
        assert_eq!(st.on_key(dead), None, "{dead:?}");
        for _ in 0..8 {
            assert_eq!(st.step(0.016), twin.step(0.016), "{dead:?}");
            assert_eq!(st.active_lens(), twin.active_lens(), "{dead:?}");
        }
    }
}
