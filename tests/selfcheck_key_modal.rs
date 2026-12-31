//! Keyboard operation of `GlassModal`: Escape dismisses like an outside click.

use vitrum::KeyCode;
use vitrum::components::{GlassModal, PointerEvent, UiRect};

const DT: f32 = 1.0 / 60.0;
const OUTSIDE: PointerEvent = PointerEvent::Down { x: 10.0, y: 10.0 };

const OTHER_KEYS: [KeyCode; 17] = [
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Tab,
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Char('a'),
    KeyCode::Char(' '),
    KeyCode::Char('\u{1b}'),
    KeyCode::Char('q'),
];

fn run(modal: &mut GlassModal, frames: usize) {
    for _ in 0..frames {
        modal.step(DT);
    }
}

fn opened(frames: usize) -> GlassModal {
    let mut modal = GlassModal::new(UiRect::new(0.0, 0.0, 800.0, 600.0), 400.0, 240.0, 20.0);
    modal.set_open(true);
    run(&mut modal, frames);
    modal
}

fn state(modal: &GlassModal) -> String {
    format!(
        "{} {} {:?}",
        modal.is_open(),
        modal.scrim_opacity(),
        modal.lens_spec()
    )
}

/// Both must look and animate the same on every frame until settled.
fn assert_same_until_settled(a: &mut GlassModal, b: &mut GlassModal, case: &str) {
    for frame in 0..240 {
        assert_eq!(state(a), state(b), "{case}, frame {frame}");
        assert_eq!(a.step(DT), b.step(DT), "{case}, frame {frame}");
    }
}

#[test]
fn escape_dismisses_like_an_outside_click() {
    for (case, frames) in [("just opened", 0), ("mid-reveal", 5), ("settled", 240)] {
        let mut keyed = opened(frames);
        let mut clicked = opened(frames);
        let answer = keyed.on_key(KeyCode::Escape);
        assert!(answer, "{case}");
        assert_eq!(answer, clicked.on_pointer(OUTSIDE), "{case}");
        assert!(!keyed.is_open(), "{case}");
        assert_same_until_settled(&mut keyed, &mut clicked, case);
        assert!(keyed.lens_spec().is_none(), "{case}");
    }
}

fn closed_cases() -> [(&'static str, GlassModal); 4] {
    let never = GlassModal::new(UiRect::new(0.0, 0.0, 800.0, 600.0), 400.0, 240.0, 20.0);
    let mut closing = opened(240);
    closing.set_open(false);
    run(&mut closing, 3);
    let mut closed = closing.clone();
    run(&mut closed, 240);
    let mut escaped = opened(240);
    escaped.on_key(KeyCode::Escape);
    [
        ("never opened", never),
        ("mid-close", closing),
        ("fully closed", closed),
        ("after Escape", escaped),
    ]
}

#[test]
fn keys_on_a_closed_modal_do_nothing() {
    for key in OTHER_KEYS.into_iter().chain([KeyCode::Escape]) {
        for (case, mut modal) in closed_cases() {
            let mut twin = modal.clone();
            assert!(!modal.on_key(key), "{case} {key:?}");
            assert!(!modal.is_open(), "{case} {key:?}");
            assert_same_until_settled(&mut modal, &mut twin, case);
        }
    }
}

#[test]
fn other_keys_leave_an_open_modal_alone() {
    for key in OTHER_KEYS {
        for frames in [0, 5, 240] {
            let mut modal = opened(frames);
            let mut twin = modal.clone();
            assert!(!modal.on_key(key), "{key:?}");
            assert!(modal.is_open(), "{key:?}");
            assert_same_until_settled(&mut modal, &mut twin, "other key");
        }
    }
}

#[test]
fn pointer_behaviour_is_unchanged() {
    let mut modal = opened(240);
    for event in [
        PointerEvent::Down { x: 400.0, y: 300.0 },
        PointerEvent::Move { x: 10.0, y: 10.0 },
        PointerEvent::Up { x: 10.0, y: 10.0 },
    ] {
        assert!(!modal.on_pointer(event), "{event:?}");
        assert!(modal.is_open(), "{event:?}");
    }
    assert!(modal.on_pointer(OUTSIDE));
    assert!(!modal.on_pointer(OUTSIDE));
}

#[test]
fn degenerate_geometry_never_panics() {
    for v in [f32::NAN, f32::INFINITY, 0.0, -50.0] {
        let mut modal = GlassModal::new(UiRect::new(v, v, v, v), v, v, v);
        for key in OTHER_KEYS.into_iter().chain([KeyCode::Escape]) {
            assert!(!modal.on_key(key), "closed {v} {key:?}");
        }
        modal.set_open(true);
        run(&mut modal, 5);
        for key in OTHER_KEYS {
            assert!(!modal.on_key(key), "open {v} {key:?}");
        }
        assert!(modal.on_key(KeyCode::Escape), "{v}");
        assert!(!modal.on_key(KeyCode::Escape), "{v}");
        run(&mut modal, 240);
    }
}
