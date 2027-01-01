//! Keyboard operation of the glass button: Space and Enter click with a short press pulse.

use vitrum::KeyCode;
use vitrum::components::{GlassButton, InteractionState, PointerEvent, UiRect};

use InteractionState::{Hovered, Idle, Pressed};
use PointerEvent::{Down, Leave, Move, Up};

const CLICKS: [KeyCode; 2] = [KeyCode::Space, KeyCode::Enter];
const OTHERS: [KeyCode; 14] = [
    KeyCode::Char(' '),
    KeyCode::Char('a'),
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Backspace,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
];
const INSIDE: PointerEvent = Move { x: 60.0, y: 20.0 };
const OFF_CENTRE: PointerEvent = Down { x: 90.0, y: 30.0 };
const UP: PointerEvent = Up { x: 90.0, y: 30.0 };
const OUTSIDE: PointerEvent = Move { x: 500.0, y: 500.0 };

fn button(events: &[PointerEvent]) -> GlassButton {
    let mut btn = GlassButton::pill(UiRect::new(0.0, 0.0, 100.0, 40.0));
    for &event in events {
        btn.on_pointer(event);
    }
    settle(&mut btn);
    btn
}

fn settle(btn: &mut GlassButton) {
    for _ in 0..240 {
        btn.step(1.0 / 60.0);
    }
}

fn lens(btn: &GlassButton) -> [f32; 7] {
    let l = btn.lens_spec();
    [
        l.x,
        l.y,
        l.width,
        l.height,
        l.corner_radius,
        l.refraction_boost,
        l.rim_boost,
    ]
}

/// Pointer histories that leave the button in each state.
fn starts() -> [(Vec<PointerEvent>, InteractionState); 3] {
    [
        (vec![], Idle),
        (vec![INSIDE], Hovered),
        (vec![OFF_CENTRE], Pressed),
    ]
}

#[test]
fn space_and_enter_click_pulse_and_return_to_the_state_before() {
    for key in CLICKS {
        for (events, before) in starts() {
            let rest = button(&events);
            let mut btn = button(&events);
            assert!(btn.on_key(key));
            assert_eq!(btn.state(), Pressed);
            assert_eq!(btn.lens_spec().refraction_boost, 1.50);
            assert!(btn.step(0.1));
            assert_eq!(btn.state(), Pressed);
            // A held press is already compressed and leaning: the key changes nothing drawn.
            if before == Pressed {
                assert_eq!(lens(&btn), lens(&rest));
            } else {
                assert!(btn.lens_spec().width < rest.lens_spec().width);
                assert!(btn.lens_spec().rim_boost > rest.lens_spec().rim_boost);
                // No lean: the lens stays centred.
                let l = btn.lens_spec();
                assert!((l.x + 0.5 * l.width - 50.0).abs() < 1e-4);
                assert!((l.y + 0.5 * l.height - 20.0).abs() < 1e-4);
            }
            assert!(btn.step(0.03));
            assert_eq!(btn.state(), before);
            settle(&mut btn);
            assert!(!btn.step(1.0 / 60.0));
            assert_eq!(lens(&btn), lens(&rest), "{key:?} from {before:?}");
        }
    }
}

#[test]
fn step_time_spends_the_pulse() {
    let mut btn = button(&[]);
    btn.on_key(KeyCode::Enter);
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        btn.step(dt);
        assert_eq!(btn.state(), Pressed, "dt {dt}");
    }
    // A repeated key starts the time again.
    btn.step(0.1);
    assert!(btn.on_key(KeyCode::Enter));
    btn.step(0.1);
    assert_eq!(btn.state(), Pressed);
    assert!(
        btn.step(0.03),
        "the step that ends the pulse changes the lens"
    );
    assert_eq!(btn.state(), Idle);
    btn.on_key(KeyCode::Space);
    assert!(btn.step(10.0));
    assert_eq!(btn.state(), Idle);
}

#[test]
fn other_keys_change_nothing() {
    for key in OTHERS {
        for (events, before) in starts() {
            let rest = button(&events);
            let mut btn = button(&events);
            assert!(!btn.on_key(key));
            assert!(!btn.step(1.0 / 60.0), "{key:?}");
            assert_eq!(btn.state(), before);
            assert_eq!(lens(&btn), lens(&rest));
        }
    }
}

#[test]
fn pointer_during_a_pulse_keeps_its_own_result_and_never_sticks() {
    let cases: [(&[PointerEvent], PointerEvent, bool, InteractionState); 8] = [
        (&[], UP, false, Hovered),
        (&[], Leave, false, Idle),
        (&[], INSIDE, false, Hovered),
        (&[INSIDE], OUTSIDE, false, Idle),
        (&[INSIDE], Leave, false, Idle),
        (&[], OFF_CENTRE, false, Pressed),
        (&[OFF_CENTRE], UP, true, Hovered),
        (&[OFF_CENTRE], Leave, false, Idle),
    ];
    for (events, event, clicked, after) in cases {
        let mut btn = button(events);
        btn.on_key(KeyCode::Enter);
        assert_eq!(btn.on_pointer(event), clicked, "{events:?} {event:?}");
        assert_eq!(btn.state(), Pressed);
        settle(&mut btn);
        assert_eq!(btn.state(), after, "{events:?} {event:?}");
        let mut twin = button(events);
        twin.on_pointer(event);
        settle(&mut twin);
        assert_eq!(lens(&btn), lens(&twin), "{events:?} {event:?}");
    }
}
