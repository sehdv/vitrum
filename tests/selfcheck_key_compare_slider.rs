//! Keyboard operation of `GlassCompareSlider`.

use vitrum::KeyCode;
use vitrum::components::{GlassCompareSlider, PointerEvent, UiRect};

const BOUNDS: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 220.0,
    height: 80.0,
};

const DT: f32 = 1.0 / 60.0;

const KEYS: [KeyCode; 8] = [
    KeyCode::Right,
    KeyCode::Up,
    KeyCode::Left,
    KeyCode::Down,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Home,
    KeyCode::End,
];

const UNUSED: [KeyCode; 7] = [
    KeyCode::Tab,
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Escape,
    KeyCode::Char('a'),
    KeyCode::Backspace,
    KeyCode::Delete,
];

#[test]
fn each_key_moves_by_its_step_and_stops_at_the_ends() {
    use KeyCode::{Down, End, Home, Left, PageDown, PageUp, Right, Up};
    let keys = [
        (Right, 0.01),
        (Up, 0.01),
        (Left, -0.01),
        (Down, -0.01),
        (PageUp, 0.1),
        (PageDown, -0.1),
        (Home, -1.0),
        (End, 1.0),
    ];
    for start in [0.0_f32, 0.005, 0.5, 0.995, 1.0] {
        for (key, delta) in keys {
            let what = format!("{key:?} from {start}");
            let want = (start + delta).clamp(0.0, 1.0);
            let mut s = GlassCompareSlider::new(BOUNDS, start);
            let got = s.on_key(key);
            assert!((s.split() - want).abs() < 1e-5, "{what}: {}", s.split());
            assert_eq!(got, (want != start).then_some(s.split()), "{what}");
        }
    }
}

#[test]
fn repeated_steps_land_exactly_on_the_ends() {
    for (up, down, presses) in [
        (KeyCode::Right, KeyCode::Left, 100),
        (KeyCode::Up, KeyCode::Down, 100),
        (KeyCode::PageUp, KeyCode::PageDown, 10),
    ] {
        let mut s = GlassCompareSlider::new(BOUNDS, 0.0);
        for (key, end) in [(up, 1.0), (down, 0.0), (up, 1.0)] {
            for press in 0..presses {
                assert!(s.on_key(key).is_some(), "{key:?} press {press}");
            }
            assert_eq!(s.split(), end, "{key:?}");
            assert_eq!(s.on_key(key), None, "{key:?} past the end");
        }
    }
}

#[test]
fn any_start_reports_exactly_the_changes() {
    let mut starts = vec![
        -0.0,
        1e-7,
        5e-5,
        1e-4,
        0.9999,
        0.999_95,
        1.0 - f32::EPSILON,
        -5.0,
        7.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    starts.extend((0..=997_u16).map(|i| f32::from(i) / 997.0));
    for start in starts {
        for key in KEYS {
            let mut s = GlassCompareSlider::new(BOUNDS, start);
            let before = s.split();
            let got = s.on_key(key);
            let after = s.split();
            let what = format!("{key:?} from {start}: {after}");
            assert!((0.0..=1.0).contains(&after), "{what}");
            assert_eq!(got, (after != before).then_some(after), "{what}");
        }
    }
}

#[test]
fn unused_keys_change_nothing() {
    for dragging in [false, true] {
        let mut s = GlassCompareSlider::new(BOUNDS, 0.5);
        if dragging {
            s.on_pointer(PointerEvent::Down { x: 60.0, y: 40.0 });
            s.step(DT);
        }
        let before = format!("{s:?}");
        for key in UNUSED {
            assert_eq!(s.on_key(key), None, "{key:?}");
            assert_eq!(format!("{s:?}"), before, "{key:?}");
        }
    }
}

#[test]
fn a_key_animates_like_the_setter_and_the_pointer() {
    for key in KEYS {
        let mut keyed = GlassCompareSlider::new(BOUNDS, 0.5);
        let mut set = keyed.clone();
        let got = keyed.on_key(key).expect("every key moves from the middle");
        set.set_split(got);
        for _ in 0..60 {
            assert_eq!(keyed.step(DT), set.step(DT), "{key:?}");
            assert_eq!(keyed.lens_spec(), set.lens_spec(), "{key:?}");
            assert_eq!(keyed.stretch(), set.stretch(), "{key:?}");
        }
    }
    let mut keyed = GlassCompareSlider::new(BOUNDS, 0.5);
    let mut tapped = keyed.clone();
    let got = keyed.on_key(KeyCode::End);
    assert_eq!(
        got,
        tapped.on_pointer(PointerEvent::Down { x: 220.0, y: 40.0 })
    );
    tapped.on_pointer(PointerEvent::Up { x: 220.0, y: 40.0 });
    assert_eq!(format!("{keyed:?}"), format!("{tapped:?}"));
}

#[test]
fn a_key_during_a_drag_keeps_the_drag() {
    let mut s = GlassCompareSlider::new(BOUNDS, 0.0);
    s.on_pointer(PointerEvent::Down { x: 110.0, y: 40.0 });
    assert!(s.on_key(KeyCode::PageUp).is_some());
    assert!((s.split() - 0.6).abs() < 1e-5);
    let moved = s.on_pointer(PointerEvent::Move { x: 55.0, y: 40.0 });
    assert_eq!(moved, Some(0.25));
}

#[test]
fn keys_need_no_geometry() {
    for bounds in [
        UiRect::new(0.0, 0.0, 0.0, 80.0),
        UiRect::new(0.0, 0.0, -10.0, -10.0),
        UiRect::new(f32::NAN, f32::NAN, f32::NAN, f32::NAN),
    ] {
        let mut s = GlassCompareSlider::new(bounds, 0.5);
        assert_eq!(s.on_key(KeyCode::End), Some(1.0));
        assert_eq!(s.on_key(KeyCode::Home), Some(0.0));
        assert_eq!(s.on_key(KeyCode::Left), None);
    }
}

/// The key table in whole percent, so the model has no rounding.
fn model(percent: i32, key: KeyCode) -> i32 {
    let next = match key {
        KeyCode::Right | KeyCode::Up => percent + 1,
        KeyCode::Left | KeyCode::Down => percent - 1,
        KeyCode::PageUp => percent + 10,
        KeyCode::PageDown => percent - 10,
        KeyCode::Home => 0,
        KeyCode::End => 100,
        _ => percent,
    };
    next.clamp(0, 100)
}

#[test]
fn long_key_walks_match_a_whole_percent_model() {
    let mut seed = 0x2545_f491_u32;
    let mut presses = 0;
    for start in 0..=100_u8 {
        let mut percent = i32::from(start);
        let mut s = GlassCompareSlider::new(BOUNDS, f32::from(start) / 100.0);
        for press in 0..2000 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            // Mostly single steps, so long runs stay away from the ends that reset rounding.
            let key = if seed % 100 < 98 {
                KEYS[(seed >> 8) as usize % 4]
            } else {
                KEYS[(seed >> 8) as usize % 8]
            };
            let what = format!("start {start}, press {press}, {key:?}");
            let next = model(percent, key);
            let got = s.on_key(key);
            assert_eq!(got.is_some(), next != percent, "{what}: {}", s.split());
            percent = next;
            match percent {
                0 => assert_eq!(s.split(), 0.0, "{what}"),
                100 => assert_eq!(s.split(), 1.0, "{what}"),
                p => assert!(
                    (s.split() - p as f32 / 100.0).abs() < 1e-4,
                    "{what}: {}",
                    s.split()
                ),
            }
            presses += 1;
        }
    }
    assert_eq!(presses, 202_000);
}

#[test]
fn keys_work_from_any_pointer_position() {
    let mut cases = 0;
    for x in [
        -50.0,
        0.0,
        0.011,
        2.2,
        73.3,
        219.989,
        220.0,
        225.0,
        f32::NAN,
    ] {
        for key in KEYS {
            let mut s = GlassCompareSlider::new(BOUNDS, 0.5);
            s.on_pointer(PointerEvent::Down { x: 100.0, y: 40.0 });
            s.on_pointer(PointerEvent::Move { x, y: 40.0 });
            s.on_pointer(PointerEvent::Leave);
            let before = s.split();
            let got = s.on_key(key);
            let what = format!("{key:?} after x {x}: {}", s.split());
            assert!((0.0..=1.0).contains(&s.split()), "{what}");
            assert_eq!(got, (s.split() != before).then_some(s.split()), "{what}");
            // The key does not start a drag.
            let moved = s.on_pointer(PointerEvent::Move { x: 10.0, y: 40.0 });
            assert_eq!(moved, None, "{what}");
            cases += 1;
        }
    }
    assert_eq!(cases, 72);
}

#[test]
fn a_key_retargets_a_running_spring_and_the_lens_comes_to_rest() {
    for first in KEYS {
        for second in KEYS {
            let mut keyed = GlassCompareSlider::new(BOUNDS, 0.5);
            let mut set = keyed.clone();
            for key in [first, second] {
                keyed.on_key(key);
                set.set_split(keyed.split());
                for _ in 0..3 {
                    assert_eq!(keyed.step(DT), set.step(DT), "{first:?} {second:?}");
                    assert_eq!(keyed.lens_spec(), set.lens_spec(), "{first:?} {second:?}");
                    assert_eq!(keyed.stretch(), set.stretch(), "{first:?} {second:?}");
                }
            }
            let mut frames = 0;
            while keyed.step(DT) {
                frames += 1;
                assert!(frames < 600, "{first:?} {second:?} never rests");
            }
            let rest = BOUNDS.width * keyed.split() - 10.0;
            let lens = keyed.lens_spec();
            assert!(
                (lens.x - rest).abs() < 0.5,
                "{first:?} {second:?}: {}",
                lens.x
            );
        }
    }
}
