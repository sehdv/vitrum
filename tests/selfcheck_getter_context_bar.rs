//! The context bar tells a screen reader whether it is shown and how many actions it has.

use vitrum::KeyCode;
use vitrum::components::{GlassContextBar, PointerEvent, UiRect};

const VIEWPORT: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 600.0,
    height: 400.0,
};
const SELECTION: UiRect = UiRect {
    x: 200.0,
    y: 180.0,
    width: 100.0,
    height: 24.0,
};

fn show(bar: &mut GlassContextBar) {
    bar.show_above(SELECTION, 200.0, 36.0, VIEWPORT);
}

/// The middle of slot `i` of the 200 x 36 bar shown above `SELECTION`.
fn slot(count: usize, i: usize) -> (f32, f32) {
    (150.0 + 200.0 * (i as f32 + 0.5) / count as f32, 152.0)
}

#[test]
fn count_is_the_number_of_slots_the_input_reaches() {
    for (asked, count) in [(0, 1), (1, 1), (2, 2), (5, 5), (17, 17)] {
        let mut bar = GlassContextBar::new(asked);
        assert_eq!(bar.count(), count, "new({asked})");
        for i in 0..count {
            show(&mut bar);
            let (x, y) = slot(count, i);
            assert_eq!(bar.on_pointer(PointerEvent::Down { x, y }), Some(i));
        }
        show(&mut bar);
        assert_eq!(bar.on_key(KeyCode::End), None);
        assert_eq!(bar.on_key(KeyCode::Enter), Some(bar.count() - 1));
        assert_eq!(bar.count(), count, "after input");
    }
}

#[test]
fn count_survives_the_largest_number() {
    let mut bar = GlassContextBar::new(usize::MAX);
    show(&mut bar);
    for key in [KeyCode::End, KeyCode::Right, KeyCode::Left, KeyCode::Home] {
        bar.on_key(key);
    }
    bar.step(f32::MAX);
    assert_eq!(bar.count(), usize::MAX);
}

type Act = fn(&mut GlassContextBar);

#[test]
fn visible_tells_whether_input_is_taken() {
    let cases: [(&str, Act, bool); 12] = [
        ("new", |_| {}, false),
        ("show", show, true),
        ("hide", GlassContextBar::hide, false),
        (
            "move",
            |b| {
                b.on_pointer(PointerEvent::Move { x: 200.0, y: 152.0 });
            },
            true,
        ),
        (
            "leave",
            |b| {
                b.on_pointer(PointerEvent::Leave);
            },
            true,
        ),
        (
            "up",
            |b| {
                b.on_pointer(PointerEvent::Up { x: 200.0, y: 152.0 });
            },
            true,
        ),
        (
            "click",
            |b| {
                b.on_pointer(PointerEvent::Down { x: 200.0, y: 152.0 });
            },
            false,
        ),
        (
            "press outside",
            |b| {
                b.on_pointer(PointerEvent::Down {
                    x: f32::NAN,
                    y: f32::INFINITY,
                });
            },
            false,
        ),
        (
            "enter without hover",
            |b| {
                b.on_key(KeyCode::Enter);
            },
            true,
        ),
        (
            "space on an action",
            |b| {
                b.on_key(KeyCode::Home);
                b.on_key(KeyCode::Space);
            },
            false,
        ),
        (
            "escape",
            |b| {
                b.on_key(KeyCode::Escape);
            },
            false,
        ),
        (
            "step",
            |b| {
                b.step(f32::NAN);
                b.step(10.0);
            },
            true,
        ),
    ];
    for (name, act, visible) in cases {
        let mut bar = GlassContextBar::new(3);
        if !matches!(name, "new" | "show") {
            show(&mut bar);
        }
        act(&mut bar);
        assert_eq!(bar.is_visible(), visible, "{name}");
        // The input methods answer only while the bar is shown.
        bar.on_key(KeyCode::Home);
        assert_eq!(bar.on_key(KeyCode::Enter), visible.then_some(0), "{name}");
    }
}

#[test]
fn a_hidden_bar_is_not_visible_while_it_fades() {
    let mut bar = GlassContextBar::new(3);
    show(&mut bar);
    assert!(bar.is_visible(), "shown before the fade-in");
    bar.step(1.0);
    bar.hide();
    assert!(bar.bar_lens().is_some(), "still drawn");
    assert!(!bar.is_visible());
}
