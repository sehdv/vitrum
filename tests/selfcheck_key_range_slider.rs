use vitrum::KeyCode;
use vitrum::components::{GlassRangeSlider, PointerEvent, UiRect};

use KeyCode::{Down, End, Enter, Home, Left, PageDown, PageUp, Right, Space, Up};

fn slider(low: f32, high: f32, gap: f32) -> GlassRangeSlider {
    GlassRangeSlider::new(UiRect::new(0.0, 10.0, 200.0, 8.0), low, high, gap)
}

fn near(got: (f32, f32), want: (f32, f32)) -> bool {
    (got.0 - want.0).abs() < 1e-5 && (got.1 - want.1).abs() < 1e-5
}

#[test]
fn keys_move_the_active_thumb_and_stop_at_the_other() {
    // (thumb, key, low, high, gap, expected range or None when nothing changes)
    let cases = [
        (0, Right, 0.2, 0.8, 0.1, Some((0.21, 0.8))),
        (0, Up, 0.2, 0.8, 0.1, Some((0.21, 0.8))),
        (0, Left, 0.2, 0.8, 0.1, Some((0.19, 0.8))),
        (0, Down, 0.2, 0.8, 0.1, Some((0.19, 0.8))),
        (0, PageUp, 0.2, 0.8, 0.1, Some((0.3, 0.8))),
        (0, PageDown, 0.2, 0.8, 0.1, Some((0.1, 0.8))),
        (0, Home, 0.2, 0.8, 0.1, Some((0.0, 0.8))),
        (0, End, 0.2, 0.8, 0.1, Some((0.7, 0.8))),
        (1, Right, 0.2, 0.8, 0.1, Some((0.2, 0.81))),
        (1, Up, 0.2, 0.8, 0.1, Some((0.2, 0.81))),
        (1, Left, 0.2, 0.8, 0.1, Some((0.2, 0.79))),
        (1, Down, 0.2, 0.8, 0.1, Some((0.2, 0.79))),
        (1, PageUp, 0.2, 0.8, 0.1, Some((0.2, 0.9))),
        (1, PageDown, 0.2, 0.8, 0.1, Some((0.2, 0.7))),
        (1, Home, 0.2, 0.8, 0.1, Some((0.2, 0.3))),
        (1, End, 0.2, 0.8, 0.1, Some((0.2, 1.0))),
        (0, Home, 0.0, 0.8, 0.1, None),
        (0, Left, 0.0, 0.8, 0.1, None),
        (1, End, 0.2, 1.0, 0.1, None),
        (1, PageUp, 0.2, 1.0, 0.1, None),
        (0, Right, 0.2, 0.3, 0.1, None),
        (0, End, 0.2, 0.3, 0.1, None),
        (1, Left, 0.2, 0.3, 0.1, None),
        (1, Home, 0.2, 0.3, 0.1, None),
        (0, Right, 0.7, 0.8, 0.1, None),
        (1, Left, 0.05, 0.95, 0.9, None),
        (0, End, 0.2, 0.8, 0.0, Some((0.8, 0.8))),
        (1, Home, 0.2, 0.8, 0.0, Some((0.2, 0.2))),
        (0, Right, 0.5, 0.5, 0.0, None),
        (1, Left, 0.5, 0.5, 0.0, None),
    ];
    for (thumb, key, low, high, gap, want) in cases {
        let mut s = slider(low, high, gap);
        if thumb == 1 {
            s.on_key(Enter);
        }
        let before = s.range();
        let got = s.on_key(key);
        let case = format!("thumb {thumb} {key:?} from {before:?} gap {gap}: {got:?}");
        match want {
            Some(want) => {
                assert!(got.is_some_and(|r| near(r, want)), "{case}");
                assert_eq!(got, Some(s.range()), "{case}");
            }
            None => {
                assert_eq!(got, None, "{case}");
                assert_eq!(s.range(), before, "{case}");
            }
        }
    }
}

#[test]
fn enter_and_space_switch_thumbs_and_other_keys_do_nothing() {
    let mut s = slider(0.2, 0.8, 0.1);
    assert_eq!(s.active_thumb(), 0);
    for (key, want) in [(Enter, 1), (Enter, 0), (Space, 1), (Space, 0)] {
        assert_eq!(s.on_key(key), None);
        assert_eq!((s.active_thumb(), s.range()), (want, (0.2, 0.8)));
    }
    s.on_key(Enter);
    for key in [
        KeyCode::Tab,
        KeyCode::Escape,
        KeyCode::Char(' '),
        KeyCode::Backspace,
        KeyCode::Delete,
    ] {
        assert_eq!(s.on_key(key), None, "{key:?}");
        assert_eq!((s.active_thumb(), s.range()), (1, (0.2, 0.8)), "{key:?}");
    }
}

#[test]
fn last_dragged_thumb_stays_active_and_rejected_presses_do_not_count() {
    let mut s = slider(0.2, 0.8, 0.1);
    s.on_pointer(PointerEvent::Down { x: 160.0, y: 14.0 });
    assert_eq!(s.active_thumb(), 1);
    s.on_pointer(PointerEvent::Up { x: 160.0, y: 14.0 });
    assert_eq!(s.active_thumb(), 1);
    for (x, y) in [(40.0, 500.0), (f32::NAN, 14.0), (40.0, f32::NAN)] {
        s.on_pointer(PointerEvent::Down { x, y });
        assert_eq!(s.active_thumb(), 1, "{x} {y}");
    }
    s.on_pointer(PointerEvent::Down { x: 40.0, y: 14.0 });
    s.on_pointer(PointerEvent::Leave);
    assert_eq!(s.active_thumb(), 0);
}

#[test]
fn enter_during_a_drag_leaves_the_dragged_thumb_alone() {
    let mut s = slider(0.2, 0.8, 0.1);
    s.on_pointer(PointerEvent::Down { x: 40.0, y: 14.0 });
    s.on_key(Enter);
    let moved = s.on_pointer(PointerEvent::Move { x: 60.0, y: 14.0 });
    assert!(moved.is_some_and(|r| near(r, (0.3, 0.8))), "{moved:?}");
    let keyed = s.on_key(Left);
    assert!(keyed.is_some_and(|r| near(r, (0.3, 0.79))), "{keyed:?}");
}

#[test]
fn a_key_animates_like_a_drag_to_the_same_value() {
    let mut keyed = slider(0.2, 0.8, 0.1);
    let mut dragged = keyed.clone();
    keyed.on_key(PageUp);
    dragged.on_pointer(PointerEvent::Down { x: 40.0, y: 14.0 });
    dragged.on_pointer(PointerEvent::Move { x: 60.0, y: 14.0 });
    dragged.on_pointer(PointerEvent::Up { x: 60.0, y: 14.0 });
    for _ in 0..5 {
        assert_eq!(keyed.step(0.016), dragged.step(0.016));
        for (a, b) in keyed.thumb_lenses().iter().zip(dragged.thumb_lenses()) {
            assert!((a.x - b.x).abs() < 1e-3 && a.width == b.width);
        }
    }
}

#[test]
fn keys_never_break_the_gap_or_move_against_their_direction() {
    let keys = [Right, Up, Left, Down, PageUp, PageDown, Home, End, Enter];
    for gap in [0.0, 0.01, 0.1, 0.3, 0.9, f32::NAN] {
        for width in [200.0, 0.0, -5.0, f32::NAN] {
            let track = UiRect::new(0.0, 0.0, width, 8.0);
            let mut s = GlassRangeSlider::new(track, f32::NAN, 0.8, gap);
            let min_gap = if gap.is_nan() { 0.05 } else { gap };
            let mut seed = 7_u32;
            for _ in 0..2000 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let key = keys[(seed >> 16) as usize % keys.len()];
                let before = s.range();
                let got = s.on_key(key);
                let (low, high) = s.range();
                assert!((0.0..=1.0).contains(&low) && (0.0..=1.0).contains(&high));
                assert!(high - low >= min_gap - 1e-5, "{key:?} {low} {high} {gap}");
                assert_eq!(got.is_some(), before != (low, high));
                let moved = (low - before.0) + (high - before.1);
                match key {
                    Right | Up | PageUp | End => assert!(moved >= 0.0, "{key:?} {moved}"),
                    Left | Down | PageDown | Home => assert!(moved <= 0.0, "{key:?} {moved}"),
                    _ => assert_eq!(moved, 0.0),
                }
            }
        }
    }
}

#[test]
fn repeated_presses_reach_each_limit_and_then_report_nothing() {
    let mut cases = 0;
    let mut bad = Vec::new();
    for gap in [0.0_f32, 0.01, 0.05, 0.1, 0.25, 0.333, 0.7, 0.9] {
        for i in 0..=100_u8 {
            for thumb in 0..2 {
                for (key, stop) in [(Right, End), (Up, End), (Left, Home), (Down, Home)]
                    .into_iter()
                    .chain([(PageUp, End), (PageDown, Home)])
                {
                    let at = f32::from(i) / 100.0;
                    let mut s = slider(at, at, gap);
                    if thumb == 1 {
                        s.on_key(Enter);
                    }
                    let mut jumped = s.clone();
                    jumped.on_key(stop);
                    let mut presses = 0;
                    while s.on_key(key).is_some() && presses < 200 {
                        presses += 1;
                    }
                    let (got, want) = (s.range(), jumped.range());
                    // The outer ends are exact; a limit set by the gap may round.
                    let exact = [(got.0, want.0), (got.1, want.1)].iter().all(|&(g, w)| {
                        if w == 0.0 || w == 1.0 {
                            g == w
                        } else {
                            (g - w).abs() < 2e-6
                        }
                    });
                    let idle = s.on_key(key).is_none() && s.on_key(stop).is_none();
                    if !(exact && idle && presses <= 101 && jumped.on_key(stop).is_none()) {
                        bad.push(format!("gap {gap} at {at} thumb {thumb} {key:?}: {got:?} want {want:?} after {presses}"));
                    }
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 8 * 101 * 2 * 6);
    assert!(
        bad.is_empty(),
        "{} bad, first {:?}",
        bad.len(),
        &bad[..bad.len().min(5)]
    );
}

/// The pointer rules as they were before the keys: nearest thumb, then clamp.
#[test]
fn pointer_results_are_unchanged_with_keys_in_between() {
    let keys = [
        Right,
        Left,
        PageUp,
        PageDown,
        Home,
        End,
        Enter,
        Space,
        KeyCode::Tab,
    ];
    let xs = [
        -50.0,
        -12.0,
        0.0,
        1.0,
        40.0,
        99.9,
        100.0,
        160.0,
        199.0,
        200.0,
        212.0,
        500.0,
        f32::NAN,
        f32::INFINITY,
    ];
    let mut seed = 3_u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % n
    };
    for gap in [0.0_f32, 0.1, 0.5] {
        let mut s = slider(0.2, 0.8, gap);
        let (mut drag, mut active) = (None::<usize>, 0_usize);
        for step in 0..5000 {
            let (mut low, mut high) = s.range();
            let x = xs[next(xs.len())];
            let t = (x / 200.0).clamp(0.0, 1.0);
            let kind = next(5);
            let mut apply = |thumb: usize| {
                if thumb == 0 {
                    low = t.clamp(0.0, (high - gap).max(0.0));
                } else {
                    high = t.clamp((low + gap).min(1.0), 1.0);
                }
                Some((low, high))
            };
            let (got, want) = match kind {
                0 => {
                    let hit = x.is_finite() && (-12.0..=212.0).contains(&x);
                    let want = if hit {
                        let (l, h) = s.range();
                        let thumb = usize::from((t - l).abs() > (t - h).abs());
                        (drag, active) = (Some(thumb), thumb);
                        apply(thumb)
                    } else {
                        None
                    };
                    (s.on_pointer(PointerEvent::Down { x, y: 14.0 }), want)
                }
                1 => {
                    let want = drag.filter(|_| x.is_finite()).and_then(&mut apply);
                    (s.on_pointer(PointerEvent::Move { x, y: 14.0 }), want)
                }
                2 => {
                    drag = None;
                    (s.on_pointer(PointerEvent::Up { x, y: 14.0 }), None)
                }
                _ => {
                    let key = keys[next(keys.len())];
                    if matches!(key, Enter | Space) {
                        active = 1 - active;
                    }
                    s.on_key(key);
                    assert_eq!(s.active_thumb(), active, "gap {gap} step {step} {key:?}");
                    continue;
                }
            };
            assert_eq!(got, want, "gap {gap} step {step} kind {kind} x {x}");
            assert_eq!(s.active_thumb(), active, "gap {gap} step {step} x {x}");
        }
    }
}
