//! Keyboard operation of the volume HUD.

use vitrum::KeyCode;
use vitrum::components::{GlassVolumeHud, PointerEvent, UiRect};

const UNUSED: [KeyCode; 7] = [
    KeyCode::Char('a'),
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Space,
    KeyCode::Backspace,
    KeyCode::Delete,
];
const LEVEL_KEYS: [KeyCode; 8] = [
    KeyCode::Up,
    KeyCode::Right,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Home,
    KeyCode::End,
];
const DT: f32 = 1.0 / 60.0;

fn hud(level: f32) -> GlassVolumeHud {
    GlassVolumeHud::new(UiRect::new(20.0, 100.0, 44.0, 180.0), level)
}

fn run(h: &mut GlassVolumeHud, frames: usize) {
    for _ in 0..frames {
        h.step(DT);
    }
}

fn pill(h: &GlassVolumeHud) -> Option<[f32; 3]> {
    h.pill_lens().map(|l| [l.opacity, l.width, l.height])
}

fn expected(key: KeyCode, from: f32) -> f32 {
    let next = match key {
        KeyCode::Up | KeyCode::Right => from + 0.02,
        KeyCode::Down | KeyCode::Left => from - 0.02,
        KeyCode::PageUp => from + 0.1,
        KeyCode::PageDown => from - 0.1,
        KeyCode::Home => 0.0,
        KeyCode::End => 1.0,
        _ => from,
    };
    next.clamp(0.0, 1.0)
}

#[test]
fn level_keys_step_report_and_reveal() {
    for from in [0.0, 0.01, 0.5, 0.95, 0.99, 1.0] {
        for key in LEVEL_KEYS {
            let mut h = hud(from);
            let got = h.on_key(key);
            let want = expected(key, from);
            assert!((h.level() - want).abs() < 1e-6, "{key:?} from {from}");
            assert_eq!(
                got,
                (want != from).then(|| h.level()),
                "{key:?} from {from}"
            );
            run(&mut h, 10);
            assert!(h.pill_lens().is_some(), "{key:?} from {from} stays hidden");
        }
    }
}

#[test]
fn a_key_looks_like_a_pointer_click_until_the_fade_ends() {
    // (start, key, pointer y that gives the same level)
    for (from, key, y) in [
        (0.5, KeyCode::End, 100.0),
        (0.5, KeyCode::Home, 280.0),
        (0.4, KeyCode::PageUp, 190.0),
        (1.0, KeyCode::Up, 100.0),
        (0.0, KeyCode::Down, 280.0),
    ] {
        let (mut k, mut p) = (hud(from), hud(from));
        let by_key = k.on_key(key);
        let by_pointer = p.on_pointer(PointerEvent::Down { x: 42.0, y });
        p.on_pointer(PointerEvent::Up { x: 42.0, y });
        assert_eq!(
            by_key.is_some(),
            by_pointer.is_some(),
            "{key:?} from {from}"
        );
        assert!((k.level() - p.level()).abs() < 1e-6, "{key:?} from {from}");
        for frame in 0..300 {
            assert_eq!(k.step(DT), p.step(DT), "{key:?} frame {frame}");
            assert_eq!(pill(&k), pill(&p), "{key:?} frame {frame}");
        }
        assert!(k.pill_lens().is_none());
    }
}

#[test]
fn a_key_at_an_end_restarts_the_hold() {
    for (end, key) in [(1.0, KeyCode::Up), (0.0, KeyCode::PageDown)] {
        let mut h = hud(end);
        h.on_key(key);
        run(&mut h, 70);
        assert_eq!(h.on_key(key), None);
        run(&mut h, 70);
        assert!(pill(&h).is_some_and(|p| p[0] > 0.99), "{key:?}");
    }
}

#[test]
fn repeated_steps_reach_the_ends_exactly() {
    for (from, key, end) in [(0.0, KeyCode::Up, 1.0), (1.0, KeyCode::Down, 0.0)] {
        let mut h = hud(from);
        let changes = (0..80).filter(|_| h.on_key(key).is_some()).count();
        assert_eq!(h.level(), end);
        assert_eq!(changes, 50);
    }
}

#[test]
fn unused_keys_change_nothing() {
    for key in UNUSED {
        let mut h = hud(0.5);
        assert_eq!(h.on_key(key), None);
        run(&mut h, 10);
        assert!(h.pill_lens().is_none(), "{key:?} revealed the HUD");

        // A running hold is not restarted: it ends on the same frame as without the key.
        let (mut a, mut b) = (hud(0.5), hud(0.5));
        a.set_level(0.5, 1.0);
        b.set_level(0.5, 1.0);
        run(&mut a, 30);
        run(&mut b, 30);
        assert_eq!(a.on_key(key), None);
        assert_eq!(a.level(), 0.5);
        for _ in 0..200 {
            a.step(DT);
            b.step(DT);
            assert_eq!(pill(&a), pill(&b), "{key:?}");
        }
    }
}

#[test]
fn degenerate_bounds_and_levels_stay_in_range() {
    let bad = [0.0, -10.0, f32::NAN, f32::INFINITY];
    for size in bad {
        for level in [f32::NAN, -1.0, 2.0] {
            let mut h = GlassVolumeHud::new(UiRect::new(0.0, 0.0, size, size), level);
            for key in LEVEL_KEYS {
                h.on_key(key);
                h.step(DT);
                let _ = h.pill_lens();
                assert!((0.0..=1.0).contains(&h.level()));
            }
        }
    }
}

#[test]
fn a_key_during_a_drag_leaves_the_drag_in_charge() {
    let mut h = hud(0.5);
    h.on_pointer(PointerEvent::Down { x: 42.0, y: 190.0 });
    run(&mut h, 120);
    let swollen = pill(&h).unwrap();
    assert!(h.on_key(KeyCode::PageUp).is_some());
    run(&mut h, 200);
    assert_eq!(pill(&h), Some(swollen));
    let moved = h.on_pointer(PointerEvent::Move { x: 42.0, y: 280.0 });
    assert_eq!(moved, Some(0.0));
}

/// Start levels on a fine grid, plus values just inside and outside the 1e-4 snap.
fn starts() -> Vec<f32> {
    let near = [
        0.0, 1e-7, 5e-5, 2e-4, 0.0199, 0.02, 0.0201, 0.0999, 0.1, 0.1001,
    ];
    let mut all: Vec<f32> = (0..=1000).map(|i| i as f32 / 1000.0).collect();
    all.extend(near);
    all.extend(near.map(|v| 1.0 - v));
    all
}

#[test]
fn attack_every_start_level_and_key() {
    let mut cases = 0;
    for from in starts() {
        for key in LEVEL_KEYS {
            let mut h = hud(from);
            let got = h.on_key(key);
            let mut want = expected(key, from);
            if want < 1e-4 {
                want = 0.0;
            } else if want > 1.0 - 1e-4 {
                want = 1.0;
            }
            assert!((h.level() - want).abs() < 1e-6, "{key:?} from {from}");
            assert_eq!(
                got,
                (h.level() != from).then(|| h.level()),
                "{key:?} from {from}"
            );
            cases += 1;
        }
    }
    assert_eq!(cases, 1021 * 8);
}

#[test]
fn attack_repeats_end_exactly_from_any_start_and_stay_there() {
    for from in starts() {
        for (key, end, most) in [
            (KeyCode::Up, 1.0, 51),
            (KeyCode::Left, 0.0, 51),
            (KeyCode::PageUp, 1.0, 11),
            (KeyCode::PageDown, 0.0, 11),
        ] {
            let mut h = hud(from);
            let changes = (0..80).filter(|_| h.on_key(key).is_some()).count();
            assert!(changes <= most, "{key:?} from {from}: {changes} changes");
            assert_eq!(h.level(), end, "{key:?} from {from}");
            assert_eq!(h.on_key(key), None, "{key:?} from {from}");
        }
    }
}

/// A click at the current level, in any phase of an earlier reveal, is what an end key must match.
#[test]
fn attack_an_end_key_matches_a_click_in_every_phase() {
    for (end, key, y) in [(1.0, KeyCode::End, 100.0), (0.0, KeyCode::Down, 280.0)] {
        for phase in (0..200).step_by(3) {
            let (mut k, mut p) = (hud(end), hud(end));
            for h in [&mut k, &mut p] {
                h.on_pointer(PointerEvent::Down { x: 42.0, y });
                run(h, 5);
                h.on_pointer(PointerEvent::Leave);
                run(h, phase);
            }
            assert_eq!(k.on_key(key), None);
            assert_eq!(p.on_pointer(PointerEvent::Down { x: 42.0, y }), None);
            p.on_pointer(PointerEvent::Up { x: 42.0, y });
            for frame in 0..300 {
                assert_eq!(
                    k.step(DT),
                    p.step(DT),
                    "{key:?} phase {phase} frame {frame}"
                );
                assert_eq!(pill(&k), pill(&p), "{key:?} phase {phase} frame {frame}");
            }
        }
    }
}

#[test]
fn attack_no_character_is_a_level_key() {
    let mut cases = 0;
    for c in (0..0x3000).filter_map(char::from_u32).chain(['\u{10ffff}']) {
        let mut h = hud(0.5);
        assert_eq!(h.on_key(KeyCode::Char(c)), None, "{c:?}");
        h.step(DT);
        assert!(h.level() == 0.5 && h.pill_lens().is_none(), "{c:?}");
        cases += 1;
    }
    assert_eq!(cases, 0x3000 + 1);
}

#[test]
fn attack_mixed_input_never_leaves_the_range_or_sticks() {
    let keys: Vec<KeyCode> = LEVEL_KEYS.into_iter().chain(UNUSED).collect();
    let mut seed = 1_u32;
    let mut h = hud(0.5);
    for i in 0..20_000 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let pick = (seed >> 16) as usize;
        let y = (pick % 400) as f32;
        match pick % 7 {
            0 => drop(h.on_pointer(PointerEvent::Down { x: 42.0, y })),
            1 => drop(h.on_pointer(PointerEvent::Move { x: 42.0, y })),
            2 => drop(h.on_pointer(PointerEvent::Up { x: 42.0, y })),
            3 => h.set_level(f32::NAN, f32::NAN),
            _ => drop(h.on_key(keys[pick / 7 % keys.len()])),
        }
        h.step(DT);
        assert!((0.0..=1.0).contains(&h.level()), "step {i}: {}", h.level());
    }
    h.on_pointer(PointerEvent::Leave);
    run(&mut h, 600);
    assert!(h.pill_lens().is_none());
}
