use vitrum::KeyCode;
use vitrum::components::{GlassDock, PointerEvent, UiRect};

const RIGHT: KeyCode = KeyCode::Right;
const LEFT: KeyCode = KeyCode::Left;
const HOME: KeyCode = KeyCode::Home;
const END: KeyCode = KeyCode::End;
const ENTER: KeyCode = KeyCode::Enter;
const SPACE: KeyCode = KeyCode::Space;
const ESC: KeyCode = KeyCode::Escape;
const UNUSED: [KeyCode; 8] = [
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Tab,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
    KeyCode::Backspace,
    KeyCode::Char('a'),
];

fn settle(dock: &mut GlassDock) {
    for _ in 0..240 {
        dock.step(1.0 / 60.0);
    }
}

fn snapshot(dock: &mut GlassDock) -> String {
    settle(dock);
    format!("{:?} {:?}", dock.item_scales(), dock.hover_lens())
}

/// The pointer action at the centre of item `i`.
fn over(rect: UiRect, count: usize, i: usize) -> PointerEvent {
    let [_, y] = rect.center();
    let x = rect.x + rect.width / count as f32 * (i as f32 + 0.5);
    PointerEvent::Move { x, y }
}

#[test]
fn keys_match_the_pointer_action_on_every_shape() {
    let rects = [
        UiRect::new(0.0, 0.0, 320.0, 64.0),
        UiRect::new(160.0, 300.0, 400.0, 58.0),
        UiRect::new(-90.0, -20.0, 30.0, 200.0),
    ];
    let keys = [
        LEFT, RIGHT, RIGHT, RIGHT, END, RIGHT, LEFT, HOME, LEFT, ESC, ESC, RIGHT, ESC, END, ESC,
        HOME,
    ];
    for rect in rects {
        for count in [1, 2, 5] {
            let mut dock = GlassDock::new(rect, count, 1.6);
            let mut twin = dock.clone();
            let mut at: Option<usize> = None;
            for (n, key) in keys.into_iter().enumerate() {
                let case = format!("{rect:?} items {count} key {n} {key:?}");
                at = match key {
                    RIGHT => Some(at.map_or(0, |i| (i + 1) % count)),
                    LEFT => Some(at.map_or(count - 1, |i| (i + count - 1) % count)),
                    HOME => Some(0),
                    END => Some(count - 1),
                    _ => None,
                };
                let event = at.map_or(PointerEvent::Leave, |i| over(rect, count, i));
                assert_eq!(dock.on_key(key), twin.on_pointer(event), "{case}");
                assert_eq!(snapshot(&mut dock), snapshot(&mut twin), "{case}");
                assert_eq!(dock.hover_lens().is_some(), at.is_some(), "{case}");
                for press in [ENTER, SPACE] {
                    assert_eq!(dock.on_key(press), at, "{case}");
                }
                for unused in UNUSED {
                    assert_eq!(dock.on_key(unused), None, "{case} {unused:?}");
                }
                assert_eq!(snapshot(&mut dock), snapshot(&mut twin), "{case}");
            }
        }
    }
}

#[test]
fn idle_dock_ignores_click_escape_and_unused_keys() {
    let mut dock = GlassDock::new(UiRect::new(0.0, 0.0, 320.0, 64.0), 5, 1.6);
    let before = snapshot(&mut dock);
    for key in UNUSED.into_iter().chain([ENTER, SPACE, ESC]) {
        assert_eq!(dock.on_key(key), None, "{key:?}");
        assert!(!dock.step(1.0 / 60.0), "{key:?}");
    }
    assert_eq!(snapshot(&mut dock), before);
}

#[test]
fn keys_step_from_an_off_centre_pointer_hover_and_pointer_still_works() {
    let rect = UiRect::new(0.0, 0.0, 320.0, 64.0);
    for (key, want) in [(RIGHT, 3), (LEFT, 1), (HOME, 0), (END, 4)] {
        let mut dock = GlassDock::new(rect, 5, 1.6);
        dock.on_pointer(PointerEvent::Move { x: 140.0, y: 10.0 });
        assert_eq!(dock.on_key(ENTER), Some(2));
        dock.on_key(key);
        assert_eq!(dock.on_key(ENTER), Some(want), "{key:?}");

        dock.on_pointer(PointerEvent::Move { x: 70.0, y: 10.0 });
        assert_eq!(dock.on_key(SPACE), Some(1), "{key:?}");
        dock.on_pointer(PointerEvent::Leave);
        assert_eq!(dock.on_key(SPACE), None, "{key:?}");
    }
}

#[test]
fn one_item_arrow_recentres_the_magnification() {
    let rect = UiRect::new(0.0, 0.0, 320.0, 64.0);
    let mut dock = GlassDock::new(rect, 1, 1.6);
    dock.on_pointer(PointerEvent::Move { x: 40.0, y: 32.0 });
    let off_centre = snapshot(&mut dock);
    dock.on_key(RIGHT);
    let mut twin = GlassDock::new(rect, 1, 1.6);
    twin.on_pointer(over(rect, 1, 0));
    assert_ne!(snapshot(&mut dock), off_centre);
    assert_eq!(snapshot(&mut dock), snapshot(&mut twin));
}

#[test]
fn empty_and_degenerate_docks_never_panic() {
    let nan = f32::NAN;
    for (rect, count) in [
        (UiRect::new(0.0, 0.0, 320.0, 64.0), 0),
        (UiRect::new(0.0, 0.0, 0.0, 0.0), 0),
        (UiRect::new(0.0, 0.0, 0.0, 64.0), 3),
        (UiRect::new(0.0, 0.0, 320.0, 0.0), 3),
        (UiRect::new(nan, nan, nan, nan), 3),
    ] {
        let mut dock = GlassDock::new(rect, count, 1.6);
        let usable = rect.width > 0.0 && rect.height > 0.0;
        for key in [RIGHT, LEFT, HOME, END, ENTER, SPACE, ESC] {
            let got = dock.on_key(key);
            assert!(usable || got.is_none(), "{rect:?} {count} {key:?}");
        }
        dock.on_key(END);
        assert_eq!(dock.hover_lens().is_some(), usable, "{rect:?} {count}");
    }
}

#[test]
fn every_item_is_reachable_and_clickable_on_many_shapes() {
    let mut cases = 0;
    for x in [-100_000.0, -90.0, 0.0, 160.0, 1_000_000.0] {
        for width in [1.0, 16.0, 30.0, 320.0, 401.0, 5_000.0, 100_000.0] {
            for height in [0.5, 16.0, 58.0, 4_000.0] {
                for count in (1..=12).chain([64, 257]) {
                    // At least one pixel per item.
                    if width < count as f32 {
                        continue;
                    }
                    cases += 1;
                    let rect = UiRect::new(x, -x, width, height);
                    let case = format!("{rect:?} items {count}");
                    let mut dock = GlassDock::new(rect, count, 1.6);
                    let mut twin = dock.clone();
                    assert_eq!(dock.on_key(RIGHT), None, "{case}");
                    for i in 0..count {
                        let PointerEvent::Move { x, y } = over(rect, count, i) else {
                            unreachable!()
                        };
                        let clicked = twin.on_pointer(PointerEvent::Down { x, y });
                        assert_eq!(clicked, Some(i), "{case}");
                        assert_eq!(dock.on_key(ENTER), clicked, "{case} item {i}");
                        dock.on_key(RIGHT);
                    }
                    assert_eq!(dock.on_key(SPACE), Some(0), "{case} wrap right");
                    dock.on_key(LEFT);
                    assert_eq!(dock.on_key(SPACE), Some(count - 1), "{case} wrap left");
                    dock.on_key(HOME);
                    assert_eq!(dock.on_key(SPACE), Some(0), "{case} home");
                    dock.on_key(END);
                    assert_eq!(dock.on_key(SPACE), Some(count - 1), "{case} end");
                    dock.on_key(ESC);
                    dock.on_key(LEFT);
                    assert_eq!(dock.on_key(SPACE), Some(count - 1), "{case} idle left");
                }
            }
        }
    }
    assert_eq!(cases, 1620);
}

#[test]
fn keys_in_mid_animation_keep_the_spring_state_of_the_pointer() {
    let rect = UiRect::new(12.0, 7.0, 420.0, 60.0);
    let keys = [RIGHT, END, LEFT, ESC, LEFT, HOME, ESC, RIGHT];
    let mut dock = GlassDock::new(rect, 7, 2.5);
    let mut twin = dock.clone();
    let events = [0, 6, 5, 7, 6, 0, 7, 0];
    for frames in [0, 1, 3, 11] {
        for (key, item) in keys.into_iter().zip(events) {
            let event = if key == ESC {
                PointerEvent::Leave
            } else {
                over(rect, 7, item)
            };
            dock.on_key(key);
            twin.on_pointer(event);
            for _ in 0..frames {
                assert_eq!(dock.step(1.0 / 60.0), twin.step(1.0 / 60.0));
                assert_eq!(dock.item_scales(), twin.item_scales(), "{key:?} {frames}");
            }
        }
        assert_eq!(snapshot(&mut dock), snapshot(&mut twin));
        dock.on_key(ESC);
        twin.on_pointer(PointerEvent::Leave);
    }
}

#[test]
fn extreme_bounds_never_panic() {
    let values = [
        0.0,
        -1.0,
        f32::MIN_POSITIVE,
        1.0e-44,
        1.0,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NAN,
    ];
    let mut cases = 0;
    for x in values {
        for width in values {
            for height in values {
                for count in [0, 1, 3] {
                    cases += 1;
                    let mut dock =
                        GlassDock::new(UiRect::new(x, x, width, height), count, f32::NAN);
                    for key in [RIGHT, RIGHT, LEFT, END, HOME, ENTER, SPACE, ESC, LEFT] {
                        let got = dock.on_key(key);
                        assert!(got.is_none_or(|i| i < count.max(1)), "{x} {width} {height}");
                        dock.step(1.0 / 60.0);
                    }
                }
            }
        }
    }
    assert_eq!(cases, 2187);
}
