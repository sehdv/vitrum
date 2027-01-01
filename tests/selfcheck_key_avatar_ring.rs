//! Keyboard operation of `GlassAvatarRing`.

use vitrum::KeyCode;
use vitrum::components::{GlassAvatarRing, PointerEvent, PresenceState};

const MOVE: PointerEvent = PointerEvent::Move { x: 50.0, y: 50.0 };
const DOWN: PointerEvent = PointerEvent::Down { x: 50.0, y: 50.0 };
const UP: PointerEvent = PointerEvent::Up { x: 50.0, y: 50.0 };

fn ring(events: &[PointerEvent]) -> GlassAvatarRing {
    let mut r = GlassAvatarRing::new(50.0, 50.0, 20.0);
    for &e in events {
        r.on_pointer(e);
    }
    settle(&mut r);
    r
}

fn settle(r: &mut GlassAvatarRing) {
    for _ in 0..600 {
        r.step(1.0 / 60.0);
    }
}

/// Scale and refraction boost as drawn.
fn look(r: &GlassAvatarRing) -> (f32, f32) {
    let l = r.lens();
    (l.width / 40.0, l.refraction_boost)
}

fn assert_look(r: &GlassAvatarRing, scale: f32, boost: f32) {
    let (s, b) = look(r);
    assert!((s - scale).abs() < 0.005, "scale {s}, want {scale}");
    assert_eq!(b, boost);
}

#[test]
fn enter_and_space_click_with_any_presence_and_every_time() {
    use PresenceState::{Away, Busy, Offline, Online};
    for presence in [Online, Away, Busy, Offline] {
        for key in [KeyCode::Enter, KeyCode::Space] {
            let mut r = ring(&[]);
            r.set_presence(presence);
            assert!(r.on_key(key));
            assert!(r.on_key(key));
            assert_eq!(r.presence(), presence);
        }
    }
}

#[test]
fn key_click_pulses_then_returns_to_the_state_before() {
    let cases: [(&[PointerEvent], f32, f32); 3] = [
        (&[], 1.0, 1.15),
        (&[MOVE], 1.08, 1.45),
        (&[DOWN], 0.94, 1.45),
    ];
    for (events, scale, boost) in cases {
        let mut r = ring(events);
        r.on_key(KeyCode::Enter);
        assert_eq!(look(&r).1, 1.45);
        assert!(r.step(0.1), "still held");
        assert_eq!(look(&r).1, 1.45);
        assert!(look(&r).0 < scale.max(0.95), "pressed in");
        settle(&mut r);
        assert_look(&r, scale, boost);
        assert!(!r.step(1.0 / 60.0));
    }
}

#[test]
fn only_time_passing_ends_the_hold() {
    let mut r = ring(&[]);
    r.on_key(KeyCode::Space);
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(r.step(dt), "dt {dt}");
        assert_eq!(look(&r).1, 1.45);
    }
    r.step(10.0);
    assert_eq!(look(&r).1, 1.15);
}

#[test]
fn other_keys_change_nothing() {
    use KeyCode::*;
    let others = [
        Up,
        Down,
        Left,
        Right,
        Home,
        End,
        PageUp,
        PageDown,
        Tab,
        Escape,
        Delete,
        Backspace,
        Char('a'),
        Char(' '),
    ];
    for mid_pulse in [false, true] {
        for key in others {
            let mut r = ring(&[]);
            if mid_pulse {
                r.on_key(KeyCode::Enter);
                r.step(0.05);
            }
            let before = format!("{r:?} {:?} {:?}", r.lens(), r.presence_dot_rect());
            assert!(!r.on_key(key), "{key:?}");
            let after = format!("{r:?} {:?} {:?}", r.lens(), r.presence_dot_rect());
            assert_eq!(before, after, "{key:?}");
        }
    }
}

#[test]
fn pointer_keeps_working_around_a_key_pulse() {
    let mut r = ring(&[]);
    r.on_key(KeyCode::Enter);
    assert!(!r.on_pointer(MOVE));
    assert!(!r.on_pointer(UP), "no pointer Down, no click");

    let mut r = ring(&[DOWN]);
    r.on_key(KeyCode::Enter);
    assert!(r.on_pointer(UP));

    let mut r = ring(&[MOVE]);
    r.on_key(KeyCode::Enter);
    r.on_pointer(PointerEvent::Leave);
    settle(&mut r);
    assert_look(&r, 1.0, 1.15);
}

/// Every short mix of pointer events, keys and frames. A twin that gets no keys
/// gives the pointer's answers and the resting look; a frame that changes what
/// is drawn must say so.
#[test]
fn keys_never_disturb_the_pointer_and_every_visible_change_is_reported() {
    #[derive(Debug, Clone, Copy)]
    enum Act {
        Pointer(PointerEvent),
        Key(KeyCode),
        Step(f32),
    }
    let at = |x: f32| {
        [
            PointerEvent::Move { x, y: 50.0 },
            PointerEvent::Down { x, y: 50.0 },
            PointerEvent::Up { x, y: 50.0 },
        ]
    };
    let mut acts: Vec<Act> = at(50.0)
        .into_iter()
        .chain(at(500.0))
        .map(Act::Pointer)
        .collect();
    acts.push(Act::Pointer(PointerEvent::Leave));
    acts.extend([KeyCode::Enter, KeyCode::Space].map(Act::Key));
    acts.extend([0.01, 0.12, 0.2, 10.0, f32::NAN].map(Act::Step));
    let drawn = |r: &GlassAvatarRing| format!("{:?} {:?}", r.lens(), r.presence_dot_rect());

    let n = acts.len();
    let mut ran = 0;
    for code in 0..n.pow(4) {
        let seq: Vec<Act> = (0..4).map(|i| acts[code / n.pow(i) % n]).collect();
        let (mut r, mut twin) = (ring(&[]), ring(&[]));
        for &act in &seq {
            match act {
                Act::Pointer(e) => assert_eq!(r.on_pointer(e), twin.on_pointer(e), "{seq:?}"),
                Act::Key(k) => assert!(r.on_key(k), "{seq:?}"),
                Act::Step(dt) => {
                    // Only the boost: the spring itself returns `false` on the
                    // frame that snaps it onto its target.
                    let before = r.lens().refraction_boost;
                    let moving = r.step(dt);
                    twin.step(dt);
                    let after = r.lens().refraction_boost;
                    assert!(moving || before == after, "silent redraw in {seq:?}");
                }
            }
        }
        settle(&mut r);
        settle(&mut twin);
        assert_eq!(drawn(&r), drawn(&twin), "{seq:?}");
        ran += 1;
    }
    assert_eq!(ran, 14usize.pow(4));
}
