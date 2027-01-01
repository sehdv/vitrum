//! Keyboard operation of the breadcrumb trail.

use vitrum::KeyCode;
use vitrum::components::{GlassBreadcrumb, PointerEvent};

use KeyCode::{End, Enter, Home, Left, Right, Space};

const KEYS: [KeyCode; 16] = [
    Left,
    Right,
    Home,
    End,
    Enter,
    Space,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::Char('a'),
    KeyCode::Char(' '),
];

const TRAILS: [(f32, &[f32]); 4] = [
    (12.0, &[50.0]),
    (12.0, &[50.0, 70.0]),
    (8.0, &[40.0, 90.0, 16.0, 60.0, 33.0]),
    (0.0, &[30.0, 45.0, 20.0]),
];

fn trail(gap: f32, widths: &[f32]) -> GlassBreadcrumb {
    GlassBreadcrumb::new(10.0, 10.0, 28.0, gap, widths)
}

fn centre(gap: f32, widths: &[f32], index: usize) -> (f32, f32) {
    let before: f32 = widths[..index].iter().map(|w| w + gap).sum();
    (10.0 + before + 0.5 * widths[index], 24.0)
}

fn point(bc: &mut GlassBreadcrumb, gap: f32, widths: &[f32], index: usize) {
    let (x, y) = centre(gap, widths, index);
    assert_eq!(bc.on_pointer(PointerEvent::Move { x, y }), None);
}

/// The lens over the next frames, including whether it is still animating.
fn frames(bc: &GlassBreadcrumb) -> Vec<String> {
    let mut bc = bc.clone();
    (0..40)
        .map(|_| {
            let moving = bc.step(1.0 / 60.0);
            format!("{moving} {:?}", bc.hover_lens())
        })
        .collect()
}

fn assert_same(a: &GlassBreadcrumb, b: &GlassBreadcrumb, case: &str) {
    assert_eq!(format!("{a:?}"), format!("{b:?}"), "{case}");
    assert_eq!(frames(a), frames(b), "{case}");
}

#[derive(Debug, Clone, Copy)]
enum Start {
    Fresh,
    Left,
    Hover(usize),
}

#[test]
fn every_key_from_every_start_matches_the_pointer() {
    for (gap, widths) in TRAILS {
        let last = widths.len() - 1;
        let starts = [Start::Fresh, Start::Left]
            .into_iter()
            .chain((0..=last).map(Start::Hover));
        for start in starts {
            // 0 frames: just set; 3: still moving; 300: settled.
            for steps in [0, 3, 300] {
                let mut base = trail(gap, widths);
                // Settle on the first crumb so a later move has a way to travel.
                point(&mut base, gap, widths, 0);
                for _ in 0..300 {
                    base.step(1.0 / 60.0);
                }
                let hovered = match start {
                    Start::Fresh => {
                        base = trail(gap, widths);
                        None
                    }
                    Start::Left => {
                        base.on_pointer(PointerEvent::Leave);
                        None
                    }
                    Start::Hover(i) => {
                        point(&mut base, gap, widths, i);
                        Some(i)
                    }
                };
                for _ in 0..steps {
                    base.step(1.0 / 60.0);
                }
                for key in KEYS {
                    let case = format!("{widths:?} gap {gap} {start:?} {steps} {key:?}");
                    let mut keyed = base.clone();
                    let mut pointed = base.clone();
                    let target = match key {
                        Left => Some(hovered.map_or(last, |i| i.saturating_sub(1))),
                        Right => Some(hovered.map_or(0, |i| (i + 1).min(last))),
                        Home => Some(0),
                        End => Some(last),
                        _ => None,
                    };
                    let want = match (key, hovered) {
                        (Enter | Space, Some(i)) => {
                            let (x, y) = centre(gap, widths, i);
                            pointed.on_pointer(PointerEvent::Down { x, y })
                        }
                        _ => None,
                    };
                    // At an end the crumb stays, so the twin is left alone.
                    if let Some(i) = target.filter(|&i| Some(i) != hovered) {
                        point(&mut pointed, gap, widths, i);
                    }
                    assert_eq!(keyed.on_key(key), want, "{case}");
                    assert_same(&keyed, &pointed, &case);
                    assert_eq!(keyed.on_key(Enter), target.or(hovered), "{case}");
                }
            }
        }
    }
}

#[test]
fn keys_and_pointer_continue_from_each_other() {
    let (gap, widths) = TRAILS[2];
    let mut bc = trail(gap, widths);
    assert_eq!(bc.on_key(Right), None);
    assert_eq!(bc.on_key(Enter), Some(0));
    point(&mut bc, gap, widths, 3);
    bc.on_key(Left);
    assert_eq!(bc.on_key(Space), Some(2));
    bc.on_pointer(PointerEvent::Leave);
    assert_eq!(bc.on_key(Enter), None);
    bc.on_key(Left);
    assert_eq!(bc.on_key(Enter), Some(4));
}

#[test]
fn empty_trail_ignores_every_key() {
    let mut bc = trail(12.0, &[]);
    for key in KEYS {
        assert_eq!(bc.on_key(key), None, "{key:?}");
        assert!(!bc.step(1.0 / 60.0), "{key:?}");
        assert!(bc.hover_lens().is_none(), "{key:?}");
    }
}

/// Crumb centres by the constructor's documented fallbacks and minimums.
fn centres(x: f32, y: f32, height: f32, gap: f32, widths: &[f32]) -> Vec<(f32, f32)> {
    let finite = |v: f32, or: f32| if v.is_finite() { v } else { or };
    let mut left = finite(x, 0.0);
    let mid = finite(y, 0.0) + 0.5 * finite(height, 28.0).max(16.0);
    widths
        .iter()
        .map(|&w| {
            let w = finite(w, 48.0).max(16.0);
            let centre = left + 0.5 * w;
            left += w + finite(gap, 14.0).max(0.0);
            (centre, mid)
        })
        .collect()
}

/// Long mixed runs of keys and pointer input, frame by frame, against a twin
/// that only ever sees the pointer.
#[test]
fn random_mixed_input_matches_a_pointer_only_twin() {
    let long: Vec<f32> = (0..200).map(|i| 16.0 + (i % 7) as f32 * 11.0).collect();
    let broken = [f32::NAN, -5.0, 0.0, f32::INFINITY, 300.0, f32::NEG_INFINITY];
    let shapes: [([f32; 4], &[f32]); 6] = [
        ([10.0, 10.0, 28.0, 12.0], &[50.0]),
        ([10.0, 10.0, 28.0, 12.0], &[50.0, 70.0, 60.0]),
        ([-900.0, -40.0, 3.0, -8.0], &[20.0, 20.0, 20.0, 20.0]),
        ([f32::NAN, f32::INFINITY, f32::NAN, f32::NAN], &broken),
        ([0.0, 0.0, 120.0, 0.0], &[16.0, 500.0]),
        ([5.0, 5.0, 28.0, 4.0], &long),
    ];
    let mut cases = 0;
    let mut seed = 0x2545_f491_u32;
    let mut random = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    for ([x, y, height, gap], widths) in shapes {
        let at = centres(x, y, height, gap, widths);
        let last = at.len() - 1;
        let mut keyed = GlassBreadcrumb::new(x, y, height, gap, widths);
        let mut pointed = keyed.clone();
        let mut hovered: Option<usize> = None;
        for turn in 0..3000 {
            let case = format!("shape {x} {gap} len {} turn {turn}", at.len());
            match random(10) {
                0 => {
                    let i = random(at.len());
                    let event = PointerEvent::Move {
                        x: at[i].0,
                        y: at[i].1,
                    };
                    assert_eq!(keyed.on_pointer(event), None, "{case}");
                    pointed.on_pointer(event);
                    hovered = Some(i);
                }
                1 => {
                    keyed.on_pointer(PointerEvent::Leave);
                    pointed.on_pointer(PointerEvent::Leave);
                    hovered = None;
                }
                2 => {
                    let i = random(at.len());
                    let event = PointerEvent::Down {
                        x: at[i].0,
                        y: at[i].1,
                    };
                    assert_eq!(keyed.on_pointer(event), Some(i), "{case}");
                    assert_eq!(pointed.on_pointer(event), Some(i), "{case}");
                }
                _ => {
                    let key = KEYS[random(KEYS.len())];
                    let target = match key {
                        Left => Some(hovered.map_or(last, |i| i.saturating_sub(1))),
                        Right => Some(hovered.map_or(0, |i| (i + 1).min(last))),
                        Home => Some(0),
                        End => Some(last),
                        _ => None,
                    };
                    let mut want = None;
                    if let (Enter | Space, Some(i)) = (key, hovered) {
                        let (x, y) = at[i];
                        want = pointed.on_pointer(PointerEvent::Down { x, y });
                        assert_eq!(want, Some(i), "{case}");
                    }
                    if let Some(i) = target.filter(|&i| Some(i) != hovered) {
                        let (x, y) = at[i];
                        pointed.on_pointer(PointerEvent::Move { x, y });
                        hovered = Some(i);
                    }
                    assert_eq!(keyed.on_key(key), want, "{case} {key:?}");
                }
            }
            for _ in 0..random(3) {
                assert_eq!(keyed.step(1.0 / 60.0), pointed.step(1.0 / 60.0), "{case}");
            }
            assert_eq!(format!("{keyed:?}"), format!("{pointed:?}"), "{case}");
            cases += 1;
        }
    }
    assert_eq!(cases, 6 * 3000);
}
