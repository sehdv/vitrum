//! Keyboard operation of `GlassTimeline`.

use vitrum::KeyCode;
use vitrum::components::{GlassTimeline, PointerEvent, TimelineEvent, UiRect};

const WIDTH: f32 = 1000.0;
const SEEKS: [(KeyCode, f32); 8] = [
    (KeyCode::Right, 0.01),
    (KeyCode::Up, 0.01),
    (KeyCode::Left, -0.01),
    (KeyCode::Down, -0.01),
    (KeyCode::PageUp, 0.1),
    (KeyCode::PageDown, -0.1),
    (KeyCode::Home, -1.0),
    (KeyCode::End, 1.0),
];

fn bounds() -> UiRect {
    UiRect::new(0.0, 20.0, WIDTH, 12.0)
}

fn timeline(progress: f32) -> GlassTimeline {
    GlassTimeline::new(bounds(), progress, Vec::new())
}

fn settle(t: &mut GlassTimeline) {
    for _ in 0..1000 {
        t.step(0.016);
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn seek_keys_move_clamp_and_report() {
    for start in [0.0, 0.005, 0.05, 0.5, 0.95, 0.995, 1.0] {
        for (key, delta) in SEEKS {
            let mut t = timeline(start);
            let want = (start + delta).clamp(0.0, 1.0);
            let got = t.on_key(key);
            if want == start {
                assert_eq!(got, None, "{key:?} at {start}");
                assert_eq!(t.progress(), start, "{key:?} at {start}");
                assert!(!t.step(0.016), "{key:?} at {start} must not animate");
            } else {
                assert!(close(t.progress(), want), "{key:?} at {start}");
                assert_eq!(got, Some(TimelineEvent::Scrubbed(t.progress())));
            }
        }
    }
}

#[test]
fn key_matches_a_pointer_click_at_the_same_place() {
    for (key, delta) in SEEKS {
        let mut keyed = timeline(0.5);
        let mut pointed = timeline(0.5);
        let want = (0.5_f32 + delta).clamp(0.0, 1.0);
        keyed.on_key(key);
        let x = want * WIDTH;
        pointed.on_pointer(PointerEvent::Down { x, y: 26.0 });
        pointed.on_pointer(PointerEvent::Up { x, y: 26.0 });
        assert!(keyed.step(0.016), "{key:?} animates");
        settle(&mut keyed);
        settle(&mut pointed);
        let (a, b) = (keyed.playhead_lens(), pointed.playhead_lens());
        assert!(close(keyed.progress(), pointed.progress()), "{key:?}");
        assert!((a.x - b.x).abs() < 1.0, "{key:?}");
        assert_eq!((a.width, a.rim_boost), (b.width, b.rim_boost), "{key:?}");
    }
}

#[test]
fn repeated_steps_land_exactly_on_the_ends() {
    for (start, key, presses, end) in [
        (0.0, KeyCode::Right, 100, 1.0),
        (1.0, KeyCode::Left, 100, 0.0),
        (0.0, KeyCode::PageUp, 10, 1.0),
        (1.0, KeyCode::PageDown, 10, 0.0),
    ] {
        let mut t = timeline(start);
        for i in 0..presses {
            assert!(t.on_key(key).is_some(), "{key:?} press {i}");
        }
        assert_eq!(t.progress(), end, "{key:?}");
        assert_eq!(t.on_key(key), None, "{key:?}");
    }
}

#[test]
fn other_keys_change_nothing() {
    for key in [
        KeyCode::Space,
        KeyCode::Enter,
        KeyCode::Tab,
        KeyCode::Escape,
        KeyCode::Backspace,
        KeyCode::Delete,
        KeyCode::Char('a'),
        KeyCode::Char(' '),
    ] {
        let mut t = GlassTimeline::new(bounds(), 0.5, vec![0.5]);
        assert_eq!(t.on_key(key), None, "{key:?}");
        assert_eq!(t.progress(), 0.5, "{key:?}");
        assert!(!t.step(0.016), "{key:?}");
    }
}

#[test]
fn seeking_crosses_markers_without_snapping() {
    for (start, key, step) in [(0.45, KeyCode::Right, 0.01), (0.55, KeyCode::Left, -0.01)] {
        let mut t = GlassTimeline::new(bounds(), start, vec![0.0, 0.5, 1.0]);
        for i in 1..=10_u8 {
            let got = t.on_key(key);
            assert!(close(t.progress(), start + step * f32::from(i)));
            assert_eq!(got, Some(TimelineEvent::Scrubbed(t.progress())));
        }
    }
}

#[test]
fn degenerate_timelines_stay_in_range() {
    let keys = SEEKS.map(|(k, _)| k);
    for width in [0.0, -5.0, f32::NAN] {
        for progress in [f32::NAN, f32::INFINITY, -3.0, 7.0] {
            let mut t =
                GlassTimeline::new(UiRect::new(0.0, 0.0, width, 12.0), progress, Vec::new());
            for key in keys {
                t.on_key(key);
                assert!((0.0..=1.0).contains(&t.progress()), "{key:?}");
            }
        }
    }
}

#[test]
fn key_during_a_drag_keeps_the_drag() {
    let mut t = timeline(0.0);
    t.on_pointer(PointerEvent::Down { x: 500.0, y: 26.0 });
    assert!(t.on_key(KeyCode::Right).is_some());
    assert!(close(t.progress(), 0.51));
    assert_eq!(t.playhead_lens().width, 24.0);
    assert_eq!(
        t.on_pointer(PointerEvent::Move { x: 200.0, y: 26.0 }),
        Some(TimelineEvent::Scrubbed(0.2))
    );
    t.on_pointer(PointerEvent::Up { x: 200.0, y: 26.0 });
    t.on_key(KeyCode::End);
    assert_eq!(t.on_pointer(PointerEvent::Move { x: 100.0, y: 26.0 }), None);
    assert_eq!(t.progress(), 1.0);
}

fn lens_centre(t: &GlassTimeline) -> f32 {
    let lens = t.playhead_lens();
    lens.x + 0.5 * lens.width
}

/// Every mix of starts and key sequences, including values a pointer leaves next to an end.
#[test]
fn attack_key_sequences_keep_the_invariants() {
    let keys = [
        KeyCode::Right,
        KeyCode::Up,
        KeyCode::Left,
        KeyCode::Down,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Space,
        KeyCode::Char('é'),
    ];
    let starts = [
        -0.0, 0.0, 0.000_05, 0.000_2, 0.009_99, 0.333, 0.5, 0.990_01, 0.999_8, 0.999_95, 1.0,
    ];
    let mut cases = 0;
    for start in starts {
        for first in keys {
            for second in keys {
                let mut t = GlassTimeline::new(bounds(), start, vec![0.0, 0.01, 0.5, 0.5, 1.0]);
                for key in [first, second] {
                    let label = format!("{start} {first:?} {second:?} at {key:?}");
                    let before = t.progress();
                    let centre = lens_centre(&t);
                    let got = t.on_key(key);
                    let after = t.progress();
                    assert_eq!(lens_centre(&t), centre, "no teleport: {label}");
                    assert!((0.0..=1.0).contains(&after), "{label}");
                    match key {
                        KeyCode::Right | KeyCode::Up | KeyCode::PageUp | KeyCode::End => {
                            assert!(after >= before, "{label}");
                            assert_eq!(got.is_none(), before == 1.0, "{label}");
                        }
                        KeyCode::Space | KeyCode::Char(_) => assert_eq!(got, None, "{label}"),
                        _ => {
                            assert!(after <= before, "{label}");
                            assert_eq!(got.is_none(), before == 0.0, "{label}");
                        }
                    }
                    if let Some(event) = got {
                        assert_eq!(event, TimelineEvent::Scrubbed(after), "{label}");
                        assert_ne!(after, before, "{label}");
                    } else {
                        assert_eq!(after, before, "{label}");
                    }
                    cases += 1;
                }
                settle(&mut t);
                let want = t.progress() * WIDTH;
                assert!(
                    (lens_centre(&t) - want).abs() < 1.0,
                    "{start} {first:?} {second:?}"
                );
            }
        }
    }
    assert_eq!(cases, 11 * 10 * 10 * 2);
}

#[test]
fn attack_keys_leave_later_pointer_input_alone() {
    let events = [
        PointerEvent::Down { x: 500.0, y: 26.0 },
        PointerEvent::Down { x: 123.0, y: 26.0 },
        PointerEvent::Down { x: 500.0, y: 500.0 },
        PointerEvent::Move { x: 700.0, y: 26.0 },
        PointerEvent::Up { x: 0.0, y: 0.0 },
        PointerEvent::Leave,
    ];
    for (key, _) in SEEKS {
        for event in events {
            let mut keyed = GlassTimeline::new(bounds(), 0.3, vec![0.5]);
            let mut plain = keyed.clone();
            keyed.on_key(key);
            assert_eq!(
                keyed.on_pointer(event),
                plain.on_pointer(event),
                "{key:?} {event:?}"
            );
            assert_eq!(
                keyed.playhead_lens().width,
                plain.playhead_lens().width,
                "{key:?} {event:?}"
            );
        }
    }
}
