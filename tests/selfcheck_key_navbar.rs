//! Keyboard operation of the navbar: keys match a click on the target item.

use vitrum::KeyCode;
use vitrum::components::{GlassNavbar, PointerEvent, UiRect};

const DT: f32 = 1.0 / 60.0;
const WIDTHS: [f32; 4] = [60.0, 120.0, 40.0, 80.0];
const GAP: f32 = 8.0;
const NAV_KEYS: [KeyCode; 4] = [KeyCode::Left, KeyCode::Right, KeyCode::Home, KeyCode::End];
const OTHER_KEYS: [KeyCode; 11] = [
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Tab,
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Escape,
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Char('a'),
];

fn nav(count: usize, active: usize) -> GlassNavbar {
    let bounds = UiRect::new(0.0, 0.0, 500.0, 48.0);
    GlassNavbar::from_widths(bounds, &WIDTHS[..count], GAP, active)
}

/// The centre of item `index`, for a click.
fn click(count: usize, index: usize) -> PointerEvent {
    let widths = &WIDTHS[..count];
    let total = widths.iter().sum::<f32>() + GAP * (count - 1) as f32;
    let before = widths[..index].iter().sum::<f32>() + GAP * index as f32;
    PointerEvent::Down {
        x: 0.5 * (500.0 - total) + before + 0.5 * widths[index],
        y: 24.0,
    }
}

fn target(key: KeyCode, from: usize, count: usize) -> usize {
    match key {
        KeyCode::Left => (from + count - 1) % count,
        KeyCode::Right => (from + 1) % count,
        KeyCode::Home => 0,
        KeyCode::End => count - 1,
        _ => from,
    }
}

fn lens(n: &GlassNavbar) -> [f32; 5] {
    let l = n.active_lens();
    [l.x, l.y, l.width, l.height, l.corner_radius]
}

fn assert_same_motion(a: &mut GlassNavbar, b: &mut GlassNavbar, case: &str) {
    for frame in 0..90 {
        assert_eq!(a.step(DT), b.step(DT), "{case} frame {frame}");
        assert_eq!(lens(a), lens(b), "{case} frame {frame}");
    }
}

#[test]
fn every_key_matches_a_click_on_its_target() {
    let mut cases = 0;
    for count in 1..=WIDTHS.len() {
        for from in 0..count {
            for key in NAV_KEYS.into_iter().chain(OTHER_KEYS) {
                // At rest, and while the lens is still moving towards `from`.
                for moving in [false, true] {
                    let case = format!("{count} items, from {from}, {key:?}, moving {moving}");
                    let mut keyed = nav(count, if moving { 0 } else { from });
                    let mut clicked = keyed.clone();
                    if moving {
                        keyed.set_active(from);
                        clicked.set_active(from);
                        keyed.step(DT);
                        clicked.step(DT);
                    }
                    let to = target(key, from, count);
                    let got = keyed.on_key(key);
                    assert_eq!(got, (to != from).then_some(to), "{case}");
                    assert_eq!(got, clicked.on_pointer(click(count, to)), "{case}");
                    assert_eq!(keyed.active(), to, "{case}");
                    assert_same_motion(&mut keyed, &mut clicked, &case);
                    cases += 1;
                }
            }
        }
    }
    // 10 (count, from) pairs x 15 keys x at rest and moving.
    assert_eq!(cases, 300);
}

#[test]
fn keys_leave_hover_alone() {
    let mut n = nav(3, 0);
    n.on_pointer(click(3, 2));
    n.on_pointer(PointerEvent::Move { x: 250.0, y: 24.0 });
    let hovered = n.hovered();
    assert!(hovered.is_some());
    for key in NAV_KEYS.into_iter().chain(OTHER_KEYS) {
        n.on_key(key);
        assert_eq!(n.hovered(), hovered, "{key:?}");
    }
}

#[test]
fn odd_construction_and_long_key_runs_stay_in_range() {
    let bounds = UiRect::new(0.0, 0.0, 300.0, 48.0);
    let cases: [(&[f32], usize); 4] = [
        (&[], 0),
        (&[], usize::MAX),
        (&[f32::NAN, f32::INFINITY, -5.0], usize::MAX),
        (&WIDTHS, 9),
    ];
    for (widths, active) in cases {
        let count = widths.len().max(1);
        let mut n = GlassNavbar::from_widths(bounds, widths, GAP, active);
        let mut model = active.min(count - 1);
        let mut seed = 7_u32;
        for turn in 0..500 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let pick = (seed >> 16) as usize;
            let key = if pick % 3 == 0 {
                OTHER_KEYS[pick / 3 % OTHER_KEYS.len()]
            } else {
                NAV_KEYS[pick / 3 % NAV_KEYS.len()]
            };
            let to = target(key, model, count);
            let case = format!("{widths:?} turn {turn} {key:?}");
            assert_eq!(n.on_key(key), (to != model).then_some(to), "{case}");
            assert_eq!(n.active(), to, "{case}");
            model = to;
            n.step(DT);
            assert!(lens(&n).iter().all(|v| v.is_finite()), "{case}");
        }
    }
}
