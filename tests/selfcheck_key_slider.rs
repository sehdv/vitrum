//! Keyboard operation of `GlassSlider`.

use vitrum::KeyCode;
use vitrum::components::{GlassSlider, PointerEvent, UiRect};

const BOUNDS: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 200.0,
    height: 24.0,
};

fn assert_near(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() < 1e-5, "{what}: got {got}, want {want}");
}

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
            let mut s = GlassSlider::new(BOUNDS, start);
            let got = s.on_key(key);
            assert_near(s.value(), want, &what);
            if want == start {
                assert_eq!(got, None, "{what}");
            } else {
                assert_eq!(got, Some(s.value()), "{what}");
            }
        }
    }
    for (start, outward) in [
        (0.0, [Left, Down, PageDown, Home]),
        (1.0, [Right, Up, PageUp, End]),
    ] {
        let mut s = GlassSlider::new(BOUNDS, start);
        for key in outward.into_iter().chain(outward) {
            assert_eq!(s.on_key(key), None, "{key:?} at {start}");
            assert_eq!(s.value(), start);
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
        let mut s = GlassSlider::new(BOUNDS, 0.0);
        for (key, end) in [(up, 1.0), (down, 0.0), (up, 1.0)] {
            for press in 0..presses {
                assert!(s.on_key(key).is_some(), "{key:?} press {press}");
            }
            assert_eq!(s.value(), end, "{key:?}");
            assert_eq!(s.on_key(key), None, "{key:?} past the end");
        }
    }
}

#[test]
fn other_keys_change_nothing() {
    for dragging in [false, true] {
        let mut s = GlassSlider::new(BOUNDS, 0.5);
        if dragging {
            s.on_pointer(PointerEvent::Down { x: 60.0, y: 12.0 });
        }
        let before = (s.value(), s.is_dragging(), s.thumb_lens());
        for key in [
            KeyCode::Tab,
            KeyCode::Enter,
            KeyCode::Space,
            KeyCode::Escape,
            KeyCode::Char('a'),
            KeyCode::Char(' '),
            KeyCode::Backspace,
            KeyCode::Delete,
        ] {
            assert_eq!(s.on_key(key), None, "{key:?}");
            assert_eq!(
                (s.value(), s.is_dragging(), s.thumb_lens()),
                before,
                "{key:?}"
            );
        }
    }
}

#[test]
fn a_key_rests_like_a_pointer_tap() {
    let mut keyed = GlassSlider::new(BOUNDS, 0.5);
    let mut tapped = keyed.clone();
    let got = keyed.on_key(KeyCode::End);
    assert_eq!(
        got,
        tapped.on_pointer(PointerEvent::Down { x: 200.0, y: 12.0 })
    );
    tapped.on_pointer(PointerEvent::Up { x: 200.0, y: 12.0 });
    assert_eq!(keyed.is_dragging(), tapped.is_dragging());
    assert_eq!(keyed.thumb_lens(), tapped.thumb_lens());
    assert_eq!(keyed.step(1.0 / 60.0), tapped.step(1.0 / 60.0));
}

#[test]
fn a_key_during_a_drag_keeps_the_drag() {
    let mut s = GlassSlider::new(BOUNDS, 0.0);
    s.on_pointer(PointerEvent::Down { x: 100.0, y: 12.0 });
    s.step(1.0 / 60.0);
    let width = s.thumb_lens().width;
    assert!(s.on_key(KeyCode::PageUp).is_some());
    assert!(s.is_dragging());
    assert_eq!(s.thumb_lens().width, width);
    assert_near(s.value(), 0.6, "key mid-drag");
    let moved = s.on_pointer(PointerEvent::Move { x: 50.0, y: 12.0 });
    assert_eq!(moved, Some(0.25));
}

#[test]
fn keys_need_no_geometry() {
    for bounds in [
        UiRect::new(0.0, 0.0, 0.0, 24.0),
        UiRect::new(0.0, 0.0, -10.0, -10.0),
        UiRect::new(f32::NAN, f32::NAN, f32::NAN, f32::NAN),
    ] {
        let mut s = GlassSlider::new(bounds, f32::NAN);
        assert_eq!(s.on_key(KeyCode::Left), None);
        assert_eq!(s.on_key(KeyCode::End), Some(1.0));
        assert_eq!(s.on_key(KeyCode::Home), Some(0.0));
    }
}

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
        let mut s = GlassSlider::new(BOUNDS, f32::from(start) / 100.0);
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
            assert_eq!(got.is_some(), next != percent, "{what}: {}", s.value());
            percent = next;
            match percent {
                0 => assert_eq!(s.value(), 0.0, "{what}"),
                100 => assert_eq!(s.value(), 1.0, "{what}"),
                p => assert!(
                    (s.value() - p as f32 / 100.0).abs() < 1e-4,
                    "{what}: {}",
                    s.value()
                ),
            }
            presses += 1;
        }
    }
    assert_eq!(presses, 202_000);
}

#[test]
fn any_start_stays_in_range_and_reports_exactly_the_changes() {
    let mut starts = vec![
        -0.0,
        f32::MIN_POSITIVE,
        1e-7,
        5e-5,
        1e-4,
        2e-4,
        0.0099,
        0.01,
        0.010_05,
        0.099_99,
        0.989_99,
        0.99,
        0.9999,
        0.999_95,
        1.0 - f32::EPSILON,
        -5.0,
        7.0,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    starts.extend((0..=997_u16).map(|i| f32::from(i) / 997.0));
    let mut cases = 0;
    for start in starts {
        for key in KEYS {
            let mut s = GlassSlider::new(BOUNDS, start);
            let before = s.value();
            let got = s.on_key(key);
            let after = s.value();
            let what = format!("{key:?} from {start}: {after}");
            assert!((0.0..=1.0).contains(&after), "{what}");
            assert_eq!(got, (after != before).then_some(after), "{what}");
            match key {
                KeyCode::Right | KeyCode::Up | KeyCode::PageUp | KeyCode::End => {
                    assert!(after >= before, "{what}");
                }
                _ => assert!(after <= before, "{what}"),
            }
            let whole = if matches!(key, KeyCode::PageUp | KeyCode::PageDown) {
                0.1
            } else {
                0.01
            };
            if !matches!(key, KeyCode::Home | KeyCode::End) && after > 0.0 && after < 1.0 {
                assert_near((after - before).abs(), whole, &what);
            }
            cases += 1;
        }
    }
    assert_eq!(cases, (19 + 998) * 8);
}

#[test]
fn a_key_leaves_a_running_thumb_spring_alone() {
    for release in [false, true] {
        for key in KEYS {
            let mut keyed = GlassSlider::new(BOUNDS, 0.5);
            keyed.on_pointer(PointerEvent::Down { x: 100.0, y: 12.0 });
            keyed.step(1.0 / 60.0);
            if release {
                keyed.on_pointer(PointerEvent::Leave);
            }
            let mut twin = keyed.clone();
            keyed.on_key(key);
            for _ in 0..30 {
                assert_eq!(keyed.step(1.0 / 60.0), twin.step(1.0 / 60.0), "{key:?}");
                assert_eq!(keyed.thumb_lens().width, twin.thumb_lens().width, "{key:?}");
            }
        }
    }
}
