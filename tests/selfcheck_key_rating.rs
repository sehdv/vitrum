//! Keyboard operation of `GlassRating`.

use vitrum::KeyCode;
use vitrum::components::{GlassRating, UiRect};

fn rating(max: usize, value: usize) -> GlassRating {
    GlassRating::new(UiRect::new(0.0, 0.0, 140.0, 26.0), max, value)
}

/// The rating `key` leads to from `from`, per the key table.
fn expected(key: KeyCode, from: usize, max: usize) -> usize {
    match key {
        KeyCode::Right | KeyCode::Up => (from + 1).min(max),
        KeyCode::Left | KeyCode::Down => from.saturating_sub(1),
        KeyCode::Home => 0,
        KeyCode::End => max,
        KeyCode::Char(c @ '0'..='9') if c as usize - '0' as usize <= max => {
            c as usize - '0' as usize
        }
        _ => from,
    }
}

fn keys() -> Vec<KeyCode> {
    use KeyCode::*;
    let mut keys = vec![
        Right, Up, Left, Down, Home, End, Enter, Space, Escape, Tab, PageUp, PageDown, Delete,
        Backspace,
    ];
    keys.extend("0123456789a-+ \u{663}\u{ff15}".chars().map(Char));
    keys
}

/// Every key from every start: the value, the return and the whole state
/// (spring included) match `set_rating` on a twin, at rest and mid-animation.
#[test]
fn every_key_acts_like_set_rating() {
    for max in [1, 5, 12] {
        for start in 0..=max {
            for moving in [false, true] {
                for key in keys() {
                    let mut r = rating(max, start);
                    if moving {
                        r = rating(max, max - start);
                        r.set_rating(start);
                        r.step(0.01);
                    }
                    let mut twin = r.clone();
                    let want = expected(key, start, max);
                    let changed = (want != start).then_some(want);
                    if changed.is_some() {
                        twin.set_rating(want);
                    }
                    let at = format!("max {max} start {start} moving {moving} {key:?}");

                    assert_eq!(r.on_key(key), changed, "{at}");
                    assert_eq!(r.rating(), want, "{at}");
                    assert_eq!(format!("{r:?}"), format!("{twin:?}"), "{at}");
                    assert_eq!(r.step(0.01), twin.step(0.01), "{at}");
                    assert_eq!(format!("{r:?}"), format!("{twin:?}"), "{at}");
                }
            }
        }
    }
}

#[test]
fn extreme_sizes_never_panic() {
    let mut r = rating(0, 0);
    assert_eq!(r.on_key(KeyCode::End), Some(1));
    assert_eq!(r.on_key(KeyCode::Right), None);

    let mut r = rating(usize::MAX, usize::MAX);
    assert_eq!(r.on_key(KeyCode::Right), None);
    assert_eq!(r.on_key(KeyCode::Left), Some(usize::MAX - 1));
    assert_eq!(r.on_key(KeyCode::Up), Some(usize::MAX));
    assert_eq!(r.on_key(KeyCode::Char('9')), Some(9));
}

/// Attack: every Unicode scalar value, so that only ASCII digits within range
/// move the rating.
#[test]
fn every_char_only_ascii_digits_within_range_set_a_rating() {
    for max in [0, 1, 5, 8, 9, 10, 12, 100] {
        let top = max.max(1);
        let start = top / 2;
        let fresh = rating(max, start);
        let mut r = fresh.clone();
        let mut moved = 0;
        let mut seen = 0;
        for c in '\0'..=char::MAX {
            seen += 1;
            let want = "0123456789"
                .find(c)
                .filter(|&digit| digit <= top && digit != start);
            assert_eq!(r.on_key(KeyCode::Char(c)), want, "max {max} {c:?}");
            if want.is_some() {
                moved += 1;
                r = fresh.clone();
            }
            assert_eq!(r.rating(), start, "max {max} {c:?}");
        }
        assert_eq!(seen, 0x11_0000 - 0x800);
        assert_eq!(moved, top.min(9) + usize::from(start > 9), "max {max}");
    }
}

/// Attack: long mixed key runs, mid-animation throughout, against a twin driven
/// only by `set_rating`.
#[test]
fn key_runs_stay_identical_to_a_pointer_driven_twin() {
    let keys = keys();
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut changes = 0;
    for max in [0, 1, 2, 7, 9, 10, 64] {
        let top = max.max(1);
        // A start above the maximum is clamped before any key.
        let mut r = rating(max, max + 3);
        let mut twin = rating(max, top);
        for turn in 0..4000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let key = keys[(seed % keys.len() as u64) as usize];
            let from = twin.rating();
            let want = expected(key, from, top);
            if want != from {
                twin.set_rating(want);
                changes += 1;
            }
            let at = format!("max {max} turn {turn} {key:?} from {from}");
            assert_eq!(r.on_key(key), (want != from).then_some(want), "{at}");
            let dt = [0.0, 0.004, 0.016, 0.3][(seed >> 32) as usize % 4];
            assert_eq!(r.step(dt), twin.step(dt), "{at}");
            assert_eq!(format!("{r:?}"), format!("{twin:?}"), "{at}");
        }
    }
    assert!(changes > 4000, "only {changes} changes");
}
