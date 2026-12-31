//! Keyboard operation of the context bar: every key is compared with its pointer twin.

use vitrum::KeyCode;
use vitrum::components::{GlassContextBar, PointerEvent, UiRect};

fn view() -> UiRect {
    UiRect::new(0.0, 0.0, 800.0, 600.0)
}
const UNUSED: [KeyCode; 7] = [
    KeyCode::Tab,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
    KeyCode::Char('a'),
];
const ALL: [KeyCode; 8] = [
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Escape,
    KeyCode::Backspace,
];

fn settle(bar: &mut GlassContextBar) {
    for _ in 0..120 {
        bar.step(1.0 / 60.0);
    }
}

fn shown(count: usize, w: f32) -> GlassContextBar {
    let mut bar = GlassContextBar::new(count);
    bar.show_above(UiRect::new(300.0, 200.0, 100.0, 20.0), w, 36.0, view());
    settle(&mut bar);
    bar
}

/// Centre of action `i`, inside the 3 px padding.
fn at(bar: &GlassContextBar, count: usize, i: usize) -> (f32, f32) {
    let lens = bar.bar_lens().expect("visible");
    let slot = (lens.width - 6.0) / count as f32;
    (
        lens.x + 3.0 + slot * (i as f32 + 0.5),
        lens.y + 0.5 * lens.height,
    )
}

fn point(bar: &mut GlassContextBar, count: usize, i: usize) {
    let (x, y) = at(bar, count, i);
    bar.on_pointer(PointerEvent::Move { x, y });
}

fn same(a: &GlassContextBar, b: &GlassContextBar, what: &str) {
    assert_eq!(format!("{a:?}"), format!("{b:?}"), "{what}");
}

#[test]
fn moves_match_the_pointer_and_wrap() {
    use KeyCode::{End, Home, Left, Right};
    let cases: [(usize, &[KeyCode], usize); 10] = [
        (4, &[Right], 0),
        (4, &[Left], 3),
        (4, &[Right, Right], 1),
        (4, &[End, Right], 0),
        (4, &[Home, Left], 3),
        (4, &[Home, Home], 0),
        (4, &[End, End], 3),
        (3, &[Right, Right, Right, Right], 0),
        (1, &[Right, Right, Left], 0),
        (1, &[End, Home], 0),
    ];
    for (count, keys, want) in cases {
        let (mut keyed, mut pointed) = (shown(count, 200.0), shown(count, 200.0));
        for &key in keys {
            assert_eq!(keyed.on_key(key), None, "{count} {keys:?}");
        }
        // The same hovers by pointer, so the lens spring has the same history.
        let mut hover = None;
        for &key in keys {
            let i = match key {
                Right => hover.map_or(0, |i| (i + 1) % count),
                Left => hover.map_or(count - 1, |i| (i + count - 1) % count),
                Home => 0,
                _ => count - 1,
            };
            hover = Some(i);
            point(&mut pointed, count, i);
        }
        assert_eq!(hover, Some(want));
        same(&keyed, &pointed, &format!("{count} {keys:?}"));
        settle(&mut keyed);
        settle(&mut pointed);
        same(&keyed, &pointed, "settled");
        assert_eq!(keyed.on_key(KeyCode::Enter), Some(want), "{count} {keys:?}");
    }
}

#[test]
fn activation_is_a_click_on_the_hovered_item() {
    for key in [KeyCode::Enter, KeyCode::Space] {
        for i in 0..4 {
            let (mut keyed, mut pointed) = (shown(4, 200.0), shown(4, 200.0));
            point(&mut keyed, 4, i);
            point(&mut pointed, 4, i);
            let (x, y) = at(&pointed, 4, i);
            assert_eq!(pointed.on_pointer(PointerEvent::Down { x, y }), Some(i));
            assert_eq!(keyed.on_key(key), Some(i));
            same(&keyed, &pointed, "after click");
        }
        let mut bar = shown(4, 200.0);
        let before = bar.clone();
        assert_eq!(bar.on_key(key), None);
        same(&bar, &before, "nothing hovered");
    }
}

#[test]
fn escape_closes_like_hide() {
    for hover in [false, true] {
        let mut keyed = shown(3, 200.0);
        if hover {
            point(&mut keyed, 3, 1);
        }
        let mut hidden = keyed.clone();
        hidden.hide();
        assert_eq!(keyed.on_key(KeyCode::Escape), None);
        same(&keyed, &hidden, "escape");
        settle(&mut keyed);
        assert!(keyed.bar_lens().is_none());
    }
}

#[test]
fn unused_keys_and_hidden_bars_change_nothing() {
    let mut bar = shown(3, 200.0);
    point(&mut bar, 3, 1);
    let before = bar.clone();
    for key in UNUSED.into_iter().chain([KeyCode::Backspace]) {
        assert_eq!(bar.on_key(key), None, "{key:?}");
        same(&bar, &before, "unused");
    }

    let never = GlassContextBar::new(3);
    let mut closed = shown(3, 200.0);
    closed.hide(); // still fading: a lens exists but the bar takes no input
    let mut clicked = shown(3, 200.0);
    clicked.on_key(KeyCode::Right);
    clicked.on_key(KeyCode::Enter);
    for mut bar in [never, closed, clicked] {
        let before = bar.clone();
        for key in ALL.into_iter().chain(UNUSED) {
            assert_eq!(bar.on_key(key), None, "{key:?}");
            same(&bar, &before, "hidden");
        }
    }
}

#[test]
fn degenerate_sizes_never_panic() {
    for (count, w, last) in [(0, 200.0, 0), (500, 0.0, 499), (7, f32::NAN, 6)] {
        let mut bar = shown(count, w);
        for key in [KeyCode::Left, KeyCode::Right, KeyCode::Home, KeyCode::End] {
            assert_eq!(bar.on_key(key), None);
        }
        assert_eq!(bar.on_key(KeyCode::Space), Some(last));
    }
}
