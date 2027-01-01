//! A press beside the members of a focus trap hides the ring and leaves the focus alone.

use vitrum::components::{PointerEvent, UiRect};
use vitrum::{FocusManager, KeyCode, LensSpec, Modifiers};

const DT: f32 = 1.0 / 60.0;

/// Elements `1..=6` in a row, 100 px apart, 40 by 20 with rounded ends.
fn row() -> FocusManager {
    let mut m = FocusManager::new();
    for id in 1..=6 {
        m.register(id, UiRect::new(100.0 * id as f32, 100.0, 40.0, 20.0), 10.0);
    }
    m
}

fn tab(m: &mut FocusManager) -> Option<u32> {
    m.on_key(Modifiers::NONE, KeyCode::Tab)
}

fn down(m: &mut FocusManager, (x, y): (f32, f32)) -> Option<u32> {
    m.on_pointer(PointerEvent::Down { x, y })
}

fn settled(m: &mut FocusManager) -> Option<LensSpec> {
    for _ in 0..600 {
        m.step(DT);
    }
    m.ring_lens()
}

/// Left edge and opacity of the ring at rest.
fn ring(m: &mut FocusManager) -> Option<(f32, f32)> {
    settled(m).map(|l| (l.x, l.opacity))
}

/// A full ring, 3 px outside element `id`.
fn around(id: u32) -> Option<(f32, f32)> {
    Some((100.0 * id as f32 - 3.0, 1.0))
}

#[test]
fn a_missed_press_in_a_trap_fades_the_ring_and_keeps_the_focus() {
    for depth in 1u32..=3 {
        for by_arrow in [false, true] {
            // Empty space, outside the trap, the earlier element, a member's cut-off corner.
            for place in 0..4 {
                let mut m = row();
                if by_arrow {
                    m.move_towards(KeyCode::Right);
                } else {
                    tab(&mut m);
                }
                for d in 1..=depth {
                    m.push_trap(&[d + 1]);
                }
                for d in (1..=depth).rev() {
                    let member = 100.0 * (d + 1) as f32;
                    let at = [
                        (5.0, 700.0),
                        (620.0, 110.0),
                        (member - 80.0, 110.0),
                        (member + 0.5, 100.5),
                    ][place];
                    let case = format!("trap {d} of {depth}, arrow {by_arrow}, press at {at:?}");
                    // A key shows the ring inside the trap.
                    assert_eq!(tab(&mut m), Some(d + 1), "{case}");
                    let before = settled(&mut m).expect(&case);
                    assert_eq!(down(&mut m, at), None, "{case}");
                    assert_eq!(m.focused(), Some(d + 1), "{case}");
                    assert!(m.step(DT), "{case}");
                    let fading = m.ring_lens().expect(&case);
                    assert!(fading.opacity > 0.0 && fading.opacity < 1.0, "{case}");
                    assert_eq!((fading.x, fading.y), (before.x, before.y), "{case}");
                    assert_eq!(ring(&mut m), None, "{case}");
                    m.pop_trap();
                    assert_eq!(m.focused(), Some(d), "{case}");
                    assert_eq!(ring(&mut m), None, "popped, {case}");
                }
                assert_eq!(tab(&mut m), Some(2));
                assert_eq!(ring(&mut m), around(2));
            }
        }
    }
}

#[test]
fn keys_show_the_ring_again_after_a_missed_press() {
    for depth in 1u32..=3 {
        for key in [KeyCode::Tab, KeyCode::Right] {
            let mut m = row();
            tab(&mut m);
            for d in 1..=depth {
                m.push_trap(&[d + 1, 6]);
            }
            down(&mut m, (5.0, 700.0));
            let moved = if key == KeyCode::Tab {
                tab(&mut m)
            } else {
                m.move_towards(key)
            };
            assert_eq!(moved, Some(6), "{depth} {key:?}");
            assert_eq!(ring(&mut m), around(6), "{depth} {key:?}");
            // Closed by the keyboard: the earlier elements carry the ring.
            for d in (1..=depth).rev() {
                m.pop_trap();
                assert_eq!(ring(&mut m), around(d), "{depth} {key:?}");
            }
        }
    }
}

#[test]
fn other_pointer_events_leave_the_ring() {
    let events = [(5.0, 700.0), (620.0, 110.0), (220.0, 110.0)]
        .into_iter()
        .flat_map(|(x, y)| [PointerEvent::Move { x, y }, PointerEvent::Up { x, y }])
        .chain([PointerEvent::Leave]);
    for event in events {
        for trapped in [false, true] {
            let mut m = row();
            tab(&mut m);
            if trapped {
                m.push_trap(&[1]);
            }
            assert_eq!(m.on_pointer(event), None, "{event:?}");
            assert_eq!(m.focused(), Some(1), "{event:?}");
            assert_eq!(ring(&mut m), around(1), "{event:?} {trapped}");
        }
    }
}

#[test]
fn the_ring_stays_hidden_and_the_tab_place_is_kept_after_a_missed_press() {
    let mut m = row();
    m.push_trap(&[2, 3, 4]);
    tab(&mut m);
    m.focus(3);
    down(&mut m, (5.0, 700.0));
    assert!(m.focus(4));
    m.register(4, UiRect::new(700.0, 300.0, 40.0, 20.0), 10.0);
    assert_eq!(ring(&mut m), None);
    assert!(m.focus(3));
    m.unregister(3);
    assert_eq!(down(&mut m, (5.0, 700.0)), None);
    assert_eq!(ring(&mut m), None);
    // Tab goes on from the removed element's place, not from the start of the trap.
    assert_eq!(tab(&mut m), Some(4));
}
