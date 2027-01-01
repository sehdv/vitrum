use vitrum::KeyCode;
use vitrum::components::{GlassColorSwatch, PointerEvent};

fn swatch(count: usize) -> GlassColorSwatch {
    let colors = (0..count).map(|i| [i as f32 / 8.0, 0.5, 0.5]).collect();
    GlassColorSwatch::new([10.0, 20.0], 24.0, 8.0, colors)
}

fn state(s: &GlassColorSwatch) -> ((usize, [f32; 3]), f32) {
    (s.selected(), s.selection_lens().x)
}

/// Expected index from the unit's key table, or `None` for "nothing happens".
fn expected(count: usize, from: usize, key: KeyCode) -> Option<usize> {
    let to = match key {
        KeyCode::Right | KeyCode::Down => (from + 1) % count,
        KeyCode::Left | KeyCode::Up => (from + count - 1) % count,
        KeyCode::Home => 0,
        KeyCode::End => count - 1,
        _ => return None,
    };
    (to != from).then_some(to)
}

const KEYS: [KeyCode; 14] = [
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
    KeyCode::Space,
    KeyCode::Enter,
    KeyCode::Tab,
    KeyCode::Escape,
    KeyCode::Backspace,
];

#[test]
fn every_key_from_every_start_matches_the_matching_click() {
    for count in [1, 2, 5] {
        for start in 0..count {
            for key in KEYS {
                let mut keyed = swatch(count);
                keyed.select(start);
                // Leave the ring mid-flight.
                keyed.step(0.03);
                let mut clicked = keyed.clone();
                let want = expected(count, start, key);
                assert_eq!(keyed.on_key(key), want, "{count} {start} {key:?}");
                if let Some(i) = want {
                    let rect = clicked.swatch_rect(i).unwrap();
                    let click = PointerEvent::Down {
                        x: rect.x + 12.0,
                        y: rect.y + 12.0,
                    };
                    assert_eq!(clicked.on_pointer(click), want);
                }
                for _ in 0..10 {
                    assert_eq!(state(&keyed), state(&clicked), "{count} {start} {key:?}");
                    assert_eq!(keyed.step(0.016), clicked.step(0.016));
                }
            }
        }
    }
}

#[test]
fn empty_list_bad_geometry_and_long_key_runs_stay_in_range() {
    let bad = [f32::NAN, f32::INFINITY, -1.0e30];
    for v in bad {
        for count in [0, 1, 7] {
            let mut s = GlassColorSwatch::new([v, v], v, v, vec![[v; 3]; count]);
            let len = count.max(1);
            let mut at = 0;
            let mut seed = 1u32;
            for _ in 0..2000 {
                seed = seed.wrapping_mul(48_271) % 2_147_483_647;
                let key = KEYS[seed as usize % KEYS.len()];
                let want = expected(len, at, key);
                assert_eq!(s.on_key(key), want);
                at = want.unwrap_or(at);
                assert_eq!(s.selected().0, at);
                s.step(0.016);
                assert!(s.selection_lens().x.is_finite());
            }
        }
    }
}
