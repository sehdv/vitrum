//! Keyboard operation of the search pill: Enter/Space expand, Escape collapses.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassSearchPill, PointerEvent, UiRect};

const DT: f32 = 1.0 / 60.0;
const IGNORED: [KeyCode; 18] = [
    Tab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Backspace,
    Char('a'),
    Char(' '),
    Char('\n'),
    Char('\r'),
    Char('\u{1b}'),
    Char('\0'),
    Char('é'),
];
const INSIDE: PointerEvent = PointerEvent::Down { x: 200.0, y: 38.0 };
const OUTSIDE: PointerEvent = PointerEvent::Down { x: 5.0, y: 500.0 };

fn pill() -> GlassSearchPill {
    GlassSearchPill::new(
        UiRect::new(150.0, 20.0, 140.0, 38.0),
        UiRect::new(40.0, 20.0, 360.0, 220.0),
    )
}

fn state(p: &GlassSearchPill) -> (bool, [f32; 7]) {
    let l = p.lens_spec();
    (
        p.is_expanded(),
        [
            l.x,
            l.y,
            l.width,
            l.height,
            l.corner_radius,
            l.refraction_boost,
            l.rim_boost,
        ],
    )
}

/// Steps both pills together and requires them to stay identical.
fn same_motion(a: &mut GlassSearchPill, b: &mut GlassSearchPill, frames: u32, case: &str) {
    assert_eq!(state(a), state(b), "{case}");
    for frame in 0..frames {
        assert_eq!(a.step(DT), b.step(DT), "{case} frame {frame}");
        assert_eq!(state(a), state(b), "{case} frame {frame}");
    }
}

#[test]
fn activation_keys_match_the_pointer() {
    for key in [Enter, Space] {
        // Frames stepped before collapsing: 0 and 5 are mid-morph, 90 is at rest.
        for frames in [0, 5, 90] {
            let case = format!("{key:?} {frames}");
            let (mut keyed, mut clicked) = (pill(), pill());
            assert!(keyed.on_key(key), "{case}");
            assert!(clicked.on_pointer(INSIDE));
            assert!(keyed.is_expanded(), "{case}");
            same_motion(&mut keyed, &mut clicked, frames, &case);

            assert!(keyed.on_key(Escape), "{case}");
            assert!(clicked.on_pointer(OUTSIDE));
            assert!(!keyed.is_expanded(), "{case}");
            same_motion(&mut keyed, &mut clicked, frames, &case);

            // Reopening mid-collapse.
            assert!(keyed.on_key(key), "{case}");
            assert!(clicked.on_pointer(PointerEvent::Down { x: 220.0, y: 38.0 }));
            same_motion(&mut keyed, &mut clicked, 90, &case);
        }
    }
}

#[test]
fn every_other_key_changes_nothing() {
    for expanded in [false, true] {
        let dead: &[KeyCode] = if expanded { &[Enter, Space] } else { &[Escape] };
        for &key in IGNORED.iter().chain(dead) {
            for frames in [0, 5, 90] {
                let case = format!("{key:?} expanded={expanded} {frames}");
                let mut a = pill();
                a.set_expanded(expanded);
                for _ in 0..frames {
                    a.step(DT);
                }
                let mut b = a.clone();
                assert!(!a.on_key(key), "{case}");
                same_motion(&mut a, &mut b, 90, &case);
            }
        }
    }
}

#[test]
fn mixed_keys_and_clicks_follow_a_two_state_model() {
    let mut p = pill();
    let mut open = false;
    for i in 0..400_usize {
        let (changed, want) = match (i * 7 + i / 5) % 6 {
            0 => (p.on_key(Enter), true),
            1 => (p.on_key(Space), true),
            2 => (p.on_key(Escape), false),
            3 => (p.on_pointer(OUTSIDE), false),
            4 => (p.on_key(IGNORED[i % IGNORED.len()]), open),
            _ => {
                p.set_expanded(!open);
                (true, !open)
            }
        };
        assert_eq!(changed, want != open, "turn {i}");
        assert_eq!(p.is_expanded(), want, "turn {i}");
        open = want;
        p.step(DT);
    }
}

#[test]
fn zero_size_rects_never_panic() {
    let zero = UiRect::new(0.0, 0.0, 0.0, 0.0);
    let mut p = GlassSearchPill::new(zero, zero);
    for key in IGNORED.into_iter().chain([Enter, Escape, Space, Escape]) {
        p.on_key(key);
        p.step(DT);
        assert!(state(&p).1.iter().all(|v| v.is_finite()), "{key:?}");
    }
}
