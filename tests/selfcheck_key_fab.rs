//! Keyboard operation of `GlassFab`.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassFab, PointerEvent};

const ALL: [KeyCode; 15] = [
    Enter,
    Space,
    Escape,
    Up,
    Down,
    Home,
    End,
    Left,
    Right,
    Tab,
    Char(' '),
    Backspace,
    PageUp,
    PageDown,
    Delete,
];
/// Requested action counts, including both clamped ends.
const COUNTS: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 99];

fn fab(count: usize) -> GlassFab {
    GlassFab::new(100.0, 300.0, 48.0, count)
}

fn click(f: &mut GlassFab, y: f32) -> Option<usize> {
    f.on_pointer(PointerEvent::Down { x: 100.0, y })
}

fn click_fab(f: &mut GlassFab) -> Option<usize> {
    click(f, 276.0)
}

fn click_slot(f: &mut GlassFab, i: usize) -> Option<usize> {
    click(f, 276.0 - (i as f32 + 1.0) * 56.0)
}

fn state(f: &GlassFab) -> String {
    format!("{f:?} {:?}", f.highlighted())
}

fn assert_same(key: &mut GlassFab, ptr: &mut GlassFab) {
    for _ in 0..90 {
        assert_eq!(key.is_expanded(), ptr.is_expanded());
        assert_eq!(key.lens_spec(), ptr.lens_spec());
        assert_eq!(key.step(1.0 / 60.0), ptr.step(1.0 / 60.0));
    }
}

#[test]
fn activation_expands_like_a_click() {
    for open in [Enter, Space] {
        let (mut key, mut ptr) = (fab(3), fab(3));
        assert_eq!(key.highlighted(), None);
        assert_eq!(key.on_key(open), click_fab(&mut ptr));
        assert_eq!(key.highlighted(), Some(0));
        assert_same(&mut key, &mut ptr);
    }
}

#[test]
fn arrows_and_ends_move_the_highlight_and_wrap() {
    for count in COUNTS {
        let n = count.clamp(1, 6);
        let mut f = fab(count);
        f.on_key(Enter);
        let mut expect = |key, want| {
            assert_eq!(f.on_key(key), None);
            assert!(f.is_expanded());
            assert_eq!(f.highlighted(), Some(want), "{key:?} of {n}");
        };
        for i in 1..=2 * n {
            expect(Up, i % n);
        }
        for i in 1..=2 * n {
            expect(Down, (2 * n - i) % n);
        }
        expect(End, n - 1);
        expect(End, n - 1);
        expect(Home, 0);
        expect(Home, 0);
    }
}

#[test]
fn activating_an_action_matches_clicking_it() {
    for count in COUNTS {
        for i in 0..count.clamp(1, 6) {
            for act in [Enter, Space] {
                let (mut key, mut ptr) = (fab(count), fab(count));
                key.on_key(Enter);
                click_fab(&mut ptr);
                assert_same(&mut key, &mut ptr);
                for _ in 0..i {
                    key.on_key(Up);
                }
                assert_eq!(key.on_key(act), Some(i));
                assert_eq!(click_slot(&mut ptr, i), Some(i));
                assert_eq!(key.highlighted(), None);
                assert_same(&mut key, &mut ptr);
            }
        }
    }
}

#[test]
fn escape_matches_an_outside_click() {
    let (mut key, mut ptr) = (fab(3), fab(3));
    key.on_key(Enter);
    click_fab(&mut ptr);
    assert_same(&mut key, &mut ptr);
    assert_eq!(key.on_key(Escape), click(&mut ptr, 900.0));
    assert_eq!(key.highlighted(), None);
    assert_same(&mut key, &mut ptr);
}

#[test]
fn every_expansion_starts_at_the_first_action() {
    let reopen: [fn(&mut GlassFab); 3] = [
        |f| {
            f.on_key(Space);
        },
        |f| {
            click_fab(f);
        },
        GlassFab::toggle,
    ];
    for open in reopen {
        let mut f = fab(4);
        f.on_key(Enter);
        f.on_key(End);
        f.on_key(Escape);
        open(&mut f);
        assert_eq!(f.highlighted(), Some(0));
        assert_eq!(f.on_key(Enter), Some(0));
    }
}

#[test]
fn unused_keys_change_nothing() {
    for expanded in [false, true] {
        let used: &[KeyCode] = if expanded {
            &[Enter, Space, Escape, Up, Down, Home, End]
        } else {
            &[Enter, Space]
        };
        for key in ALL.into_iter().filter(|k| !used.contains(k)) {
            let mut f = fab(3);
            if expanded {
                f.on_key(Enter);
                f.on_key(Up);
                f.step(1.0 / 60.0);
            }
            let before = state(&f);
            assert_eq!(f.on_key(key), None, "{key:?}");
            assert_eq!(state(&f), before, "{key:?} expanded={expanded}");
        }
    }
}

/// Model-based walk: random keys, clicks, toggles and frames, against a pointer-only twin.
#[test]
fn random_walks_match_a_pointer_twin() {
    let geometries = [
        (100.0, 300.0, 48.0),
        (-40.0, -7.5, 28.0),
        (640.0, 900.0, 96.0),
        (f32::NAN, f32::INFINITY, f32::NAN),
        (0.0, 0.0, -1.0),
    ];
    let moves = [
        PointerEvent::Move { x: 1.0, y: 2.0 },
        PointerEvent::Up { x: 100.0, y: 276.0 },
        PointerEvent::Leave,
    ];
    let mut fired = 0;
    for count in COUNTS {
        let n = count.clamp(1, 6);
        for (cx, by, size) in geometries {
            let mut key = GlassFab::new(cx, by, size, count);
            let mut ptr = key.clone();
            let base = key.lens_spec();
            let d = base.width;
            let x = base.x + 0.5 * d;
            let bottom = base.y + base.height;
            let down = |f: &mut GlassFab, i: usize| {
                let y = bottom - 0.5 * d - i as f32 * (d + 8.0);
                f.on_pointer(PointerEvent::Down { x, y })
            };
            let (mut open, mut at) = (false, 0);
            let mut seed: u64 = 0x2545_f491;
            for op in 0..4000 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let r = (seed >> 33) as usize;
                let case = format!("count {count} size {size} op {op} pick {}", r % 24);
                match r % 24 {
                    k @ 0..15 => {
                        let k = ALL[k];
                        let mut want = None;
                        match k {
                            Enter | Space if open => {
                                want = Some(at);
                                assert_eq!(down(&mut ptr, at + 1), want, "{case}");
                                open = false;
                                fired += 1;
                            }
                            Enter | Space => {
                                assert_eq!(down(&mut ptr, 0), None, "{case}");
                                (open, at) = (true, 0);
                            }
                            Escape if open => {
                                ptr.toggle();
                                open = false;
                            }
                            Up if open => at = (at + 1) % n,
                            Down if open => at = at.checked_sub(1).unwrap_or(n - 1),
                            Home if open => at = 0,
                            End if open => at = n - 1,
                            _ => {}
                        }
                        assert_eq!(key.on_key(k), want, "{case}");
                    }
                    15 => {
                        assert_eq!(down(&mut key, 0), down(&mut ptr, 0), "{case}");
                        (open, at) = (!open, 0);
                    }
                    16 => {
                        let i = 1 + (r / 24) % n;
                        assert_eq!(down(&mut key, i), down(&mut ptr, i), "{case}");
                        open = false;
                    }
                    17 => {
                        key.toggle();
                        ptr.toggle();
                        (open, at) = (!open, 0);
                    }
                    18 => {
                        let e = moves[(r / 24) % moves.len()];
                        assert_eq!(key.on_pointer(e), None, "{case}");
                        ptr.on_pointer(e);
                    }
                    _ => {
                        let dt = [1.0 / 60.0, 1.0 / 144.0, 0.0, 0.5, f32::NAN][(r / 24) % 5];
                        assert_eq!(key.step(dt), ptr.step(dt), "{case}");
                    }
                }
                assert_eq!(key.is_expanded(), open, "{case}");
                assert_eq!(key.highlighted(), open.then_some(at), "{case}");
                assert_eq!(key.lens_spec(), ptr.lens_spec(), "{case}");
            }
        }
    }
    assert!(fired > 1000, "walks fired only {fired} actions");
}
