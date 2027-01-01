//! Keyboard operation of the contrast slider.

use vitrum::KeyCode;
use vitrum::components::{GlassContrastSlider, PointerEvent, UiRect};

fn slider(value: f32) -> GlassContrastSlider {
    GlassContrastSlider::new(UiRect::new(0.0, 0.0, 200.0, 24.0), value, vec![])
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn keys_step_jump_and_pick_presets() {
    use KeyCode::{Char, Down, End, Home, Left, PageDown, PageUp, Right, Up};
    let table: &[(f32, KeyCode, Option<f32>)] = &[
        (0.5, Right, Some(0.51)),
        (0.5, Up, Some(0.51)),
        (0.5, Left, Some(0.49)),
        (0.5, Down, Some(0.49)),
        (0.5, PageUp, Some(0.6)),
        (0.5, PageDown, Some(0.4)),
        (0.5, Home, Some(0.0)),
        (0.5, End, Some(1.0)),
        (0.95, PageUp, Some(1.0)),
        (0.05, PageDown, Some(0.0)),
        (0.999_999, Right, Some(1.0)),
        (0.000_001, Left, Some(0.0)),
        (1.0, Right, None),
        (1.0, Up, None),
        (1.0, PageUp, None),
        (1.0, End, None),
        (0.0, Left, None),
        (0.0, Down, None),
        (0.0, PageDown, None),
        (0.0, Home, None),
        (7.0, Right, None),
        (-3.0, Left, None),
        (f32::NAN, Right, Some(0.37)),
        (0.5, Char('1'), Some(0.20)),
        (0.5, Char('2'), Some(0.36)),
        (0.5, Char('3'), Some(0.60)),
        (0.5, Char('4'), Some(0.85)),
        (0.36, Char('2'), None),
        (0.5, Char('5'), None),
        (0.5, Char('9'), None),
        (0.5, Char('0'), None),
        (0.5, Char('a'), None),
        (0.5, KeyCode::Enter, None),
        (0.5, KeyCode::Space, None),
        (0.5, KeyCode::Escape, None),
        (0.5, KeyCode::Tab, None),
        (0.5, KeyCode::Backspace, None),
        (0.5, KeyCode::Delete, None),
    ];
    for &(start, key, expected) in table {
        let mut s = slider(start);
        let before = s.value();
        let got = s.on_key(key);
        match expected {
            Some(e) => {
                assert!(got.is_some_and(|v| close(v, e)), "{start} {key:?}: {got:?}");
                assert!(close(s.value(), e), "{start} {key:?}");
            }
            None => {
                assert_eq!(got, None, "{start} {key:?}");
                assert_eq!(s.value(), before, "{start} {key:?}");
            }
        }
    }
}

#[test]
fn repeated_steps_reach_the_exact_ends() {
    for (up, down, presses) in [
        (KeyCode::Right, KeyCode::Left, 100),
        (KeyCode::PageUp, KeyCode::PageDown, 10),
    ] {
        let mut s = slider(0.0);
        for (key, end) in [(up, 1.0), (down, 0.0)] {
            for i in 0..presses {
                assert!(s.on_key(key).is_some(), "{key:?} press {i}");
            }
            assert_eq!(s.value(), end, "{key:?}");
            assert_eq!(s.on_key(key), None, "{key:?}");
        }
    }
}

#[test]
fn keys_animate_the_thumb_like_set_value() {
    for key in [
        KeyCode::Right,
        KeyCode::PageDown,
        KeyCode::End,
        KeyCode::Char('4'),
    ] {
        let mut by_key = slider(0.5);
        let mut by_setter = slider(0.5);
        let value = by_key.on_key(key).expect("value changes");
        by_setter.set_value(value);
        for _ in 0..5 {
            assert_eq!(by_key.step(1.0 / 60.0), by_setter.step(1.0 / 60.0));
            assert_eq!(by_key.stretch(), by_setter.stretch(), "{key:?}");
            assert_eq!(by_key.lens_spec().x, by_setter.lens_spec().x, "{key:?}");
        }
    }
}

#[test]
fn presets_are_taken_as_stored() {
    let mut s = slider(0.5);
    s.set_presets(vec![]);
    for c in '1'..='9' {
        assert_eq!(s.on_key(KeyCode::Char(c)), None);
    }
    let presets = vec![0.999_95, 0.000_05, 0.3, 0.3, 0.3, 0.3, 0.3, 0.3, 0.7, 0.8];
    s.set_presets(presets.clone());
    for (c, preset) in [('1', presets[0]), ('2', presets[1]), ('9', presets[8])] {
        assert_eq!(s.on_key(KeyCode::Char(c)), Some(preset), "{c}");
    }
}

#[test]
fn keys_leave_a_pointer_drag_alone() {
    let mut s = slider(0.5);
    s.on_key(KeyCode::Right);
    assert_eq!(s.on_pointer(PointerEvent::Move { x: 40.0, y: 12.0 }), None);
    s.on_pointer(PointerEvent::Down { x: 100.0, y: 12.0 });
    s.on_key(KeyCode::Home);
    let moved = s.on_pointer(PointerEvent::Move { x: 150.0, y: 12.0 });
    assert_eq!(moved, Some(0.75));
}

#[test]
fn every_start_value_moves_by_its_step_and_stops_at_the_ends() {
    use KeyCode::{Char, Down, End, Home, Left, PageDown, PageUp, Right, Up};
    let mut cases = 0;
    for i in 0..=1000u16 {
        for key in [
            Right,
            Up,
            Left,
            Down,
            PageUp,
            PageDown,
            Home,
            End,
            Char('3'),
        ] {
            let mut s = slider(f32::from(i) / 1000.0);
            let before = s.value();
            let expected = match key {
                Right | Up => (before + 0.01).min(1.0),
                Left | Down => (before - 0.01).max(0.0),
                PageUp => (before + 0.1).min(1.0),
                PageDown => (before - 0.1).max(0.0),
                Home => 0.0,
                End => 1.0,
                _ => 0.60,
            };
            let got = s.on_key(key);
            let after = s.value();
            assert!((after - expected).abs() < 2e-4, "{before} {key:?}: {after}");
            assert_eq!(got, (after != before).then_some(after), "{before} {key:?}");
            cases += 1;
        }
    }
    assert_eq!(cases, 1001 * 9);
}
