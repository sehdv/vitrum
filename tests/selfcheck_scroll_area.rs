//! Scroll area: bars, thumb and content dragging, wheel, keys, reveal and fading.

use vitrum::components::pagination::PaginationAxis::{self, Horizontal, Vertical};
use vitrum::components::{GlassScrollArea, PointerEvent, UiRect};
use vitrum::{KeyCode, Scroller};

/// A 200 x 100 view at (10, 20); its right edge is 210, its lower edge 120.
const BOUNDS: UiRect = UiRect {
    x: 10.0,
    y: 20.0,
    width: 200.0,
    height: 100.0,
};

fn area(w: f32, h: f32) -> GlassScrollArea {
    GlassScrollArea::new(BOUNDS, [w, h])
}

fn down(a: &mut GlassScrollArea, x: f32, y: f32) -> bool {
    a.on_pointer(PointerEvent::Down { x, y })
}

fn hover(a: &mut GlassScrollArea, x: f32, y: f32) -> bool {
    a.on_pointer(PointerEvent::Move { x, y })
}

fn up(a: &mut GlassScrollArea, x: f32, y: f32) -> bool {
    a.on_pointer(PointerEvent::Up { x, y })
}

fn settle(a: &mut GlassScrollArea) {
    for _ in 0..5000 {
        if !a.step(0.01) {
            return;
        }
    }
    panic!("never rests: {a:?}");
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.01, "{a} != {b}");
}

fn rect(a: &GlassScrollArea, axis: PaginationAxis, want: [f32; 4]) {
    let t = a.thumb(axis).expect("thumb");
    for (got, want) in [t.x, t.y, t.width, t.height].into_iter().zip(want) {
        near(got, want);
    }
}

#[test]
fn bars_exist_only_on_overflowing_axes() {
    for (w, h) in [
        (0.0, 0.0),
        (150.0, 80.0),
        (200.0, 100.0),
        (400.0, 100.0),
        (200.0, 300.0),
        (400.0, 300.0),
    ] {
        let mut a = area(w, h);
        assert_eq!(a.thumb(Horizontal).is_some(), w > 200.0, "{w} {h}");
        assert_eq!(a.thumb(Vertical).is_some(), h > 100.0, "{w} {h}");
        if w <= 200.0 && h <= 100.0 {
            for (x, y) in [(50.0, 50.0), (205.0, 50.0), (50.0, 115.0)] {
                assert!(!hover(&mut a, x, y) && !down(&mut a, x, y));
                assert!(!hover(&mut a, x - 30.0, y - 20.0) && !up(&mut a, x, y));
            }
            assert!(!a.on_pointer(PointerEvent::Leave));
            assert!(!a.on_wheel([50.0, 50.0]) && !a.on_wheel([-50.0, -50.0]));
            for key in [
                KeyCode::Down,
                KeyCode::Right,
                KeyCode::End,
                KeyCode::PageDown,
            ] {
                assert!(!a.on_key(key));
            }
            a.scroll_to([50.0, 50.0]);
            a.reveal(UiRect::new(500.0, 500.0, 10.0, 10.0));
            assert!(!a.step(0.01));
            assert_eq!(a.offset(), [0.0, 0.0]);
            assert!(a.lenses().is_empty());
        }
    }
}

#[test]
fn thumbs_have_the_stated_size_and_place() {
    // One bar: track is the side less 2 px at each end.
    let mut a = area(200.0, 400.0);
    rect(&a, Vertical, [202.0, 22.0, 6.0, 24.0]);
    let a2 = area(400.0, 100.0);
    rect(&a2, Horizontal, [12.0, 112.0, 98.0, 6.0]);
    // Under the pointer: 10 px wide, still 2 px inside.
    hover(&mut a, 203.0, 60.0);
    rect(&a, Vertical, [198.0, 22.0, 10.0, 24.0]);
    hover(&mut a, 100.0, 60.0);
    rect(&a, Vertical, [202.0, 22.0, 6.0, 24.0]);
    // Both bars: each track stops 12 px short of the far edge and they never touch.
    let mut a = area(400.0, 200.0);
    rect(&a, Vertical, [202.0, 22.0, 6.0, 43.0]);
    rect(&a, Horizontal, [12.0, 112.0, 93.0, 6.0]);
    a.scroll_to([1e9, 1e9]);
    settle(&mut a);
    rect(&a, Vertical, [202.0, 65.0, 6.0, 43.0]);
    rect(&a, Horizontal, [105.0, 112.0, 93.0, 6.0]);
    // Never shorter than 24 px, never longer than the track.
    rect(&area(200.0, 1e6), Vertical, [202.0, 22.0, 6.0, 24.0]);
    let tiny = GlassScrollArea::new(UiRect::new(0.0, 0.0, 50.0, 20.0), [50.0, 40.0]);
    rect(&tiny, Vertical, [42.0, 2.0, 6.0, 16.0]);
}

#[test]
fn a_dragged_thumb_stays_under_the_pointer() {
    // Track 96, thumb 24, so 72 px of thumb travel for 300 px of content.
    let mut a = area(200.0, 400.0);
    assert!(hover(&mut a, 205.0, 30.0));
    assert!(down(&mut a, 205.0, 30.0));
    for (y, offset) in [
        (48.0, 75.0),
        (66.0, 150.0),
        (500.0, 300.0),
        (-500.0, 0.0),
        (48.0, 75.0),
    ] {
        assert!(hover(&mut a, 100.0, y));
        near(a.offset()[1], offset);
        near(a.thumb(Vertical).unwrap().y, 22.0 + offset * 72.0 / 300.0);
    }
    assert!(hover(&mut a, 100.0, f32::NAN));
    near(a.offset()[1], 75.0);
    assert!(up(&mut a, 100.0, 48.0));
    assert!(!up(&mut a, 100.0, 48.0));
    settle(&mut a);
    near(a.offset()[1], 75.0);
    // Sideways, grabbed in the middle of the thumb.
    let mut a = area(400.0, 100.0);
    hover(&mut a, 60.0, 115.0);
    down(&mut a, 60.0, 115.0);
    hover(&mut a, 109.0, 0.0);
    near(a.offset()[0], 100.0);
    near(a.offset()[1], 0.0);
}

#[test]
fn a_press_on_the_track_goes_one_page_towards_the_pointer() {
    let mut a = area(200.0, 1000.0);
    hover(&mut a, 205.0, 100.0);
    for (y, want) in [(100.0, 60.0), (110.0, 120.0), (22.5, 60.0)] {
        assert!(down(&mut a, 205.0, y));
        up(&mut a, 205.0, y);
        settle(&mut a);
        near(a.offset()[1], want);
    }
    let mut a = area(1000.0, 100.0);
    hover(&mut a, 190.0, 115.0);
    down(&mut a, 190.0, 115.0);
    settle(&mut a);
    near(a.offset()[0], 160.0);
}

#[test]
fn a_hidden_bar_leaves_presses_to_the_content() {
    // Never hovered: the press on the strip drags the content.
    let mut a = area(200.0, 400.0);
    assert!(down(&mut a, 205.0, 100.0));
    assert!(hover(&mut a, 205.0, 60.0));
    near(a.offset()[1], 40.0);
    // Hovered first: the same press pages.
    let mut a = area(200.0, 400.0);
    hover(&mut a, 205.0, 100.0);
    down(&mut a, 205.0, 100.0);
    hover(&mut a, 205.0, 60.0);
    near(a.offset()[1], 0.0);
    up(&mut a, 205.0, 60.0);
    settle(&mut a);
    near(a.offset()[1], 60.0);
    // Still fading after movement: the bar takes it without a hover.
    let mut a = area(200.0, 1000.0);
    a.on_wheel([0.0, 100.0]);
    settle_moving(&mut a);
    down(&mut a, 205.0, 110.0);
    up(&mut a, 205.0, 110.0);
    settle(&mut a);
    near(a.offset()[1], 160.0);
}

/// Steps until the offset has stopped, while the bars are still shown.
fn settle_moving(a: &mut GlassScrollArea) {
    for _ in 0..60 {
        a.step(0.01);
    }
    assert!(!a.lenses().is_empty());
}

#[test]
fn dragging_the_content_moves_like_a_scroller() {
    for speed in [0.0, 500.0, 4000.0, -4000.0] {
        let mut a = area(150.0, 1000.0);
        let mut s = Scroller::new(1000.0, 100.0);
        assert!(down(&mut a, 100.0, 70.0));
        s.begin_drag(70.0);
        for i in 1..=10 {
            let y = 70.0 - speed * 0.01 * i as f32;
            assert!(hover(&mut a, 100.0 - 5.0 * i as f32, y));
            s.drag_to(y);
            assert!(a.step(0.01));
            s.step(0.01);
            assert_eq!(a.offset(), [0.0, s.offset()]);
        }
        assert!(up(&mut a, 0.0, 0.0));
        s.end_drag();
        for _ in 0..300 {
            a.step(0.01);
            s.step(0.01);
            assert_eq!(a.offset(), [0.0, s.offset()]);
        }
    }
    // Both axes move together; Leave lets go.
    let mut a = area(400.0, 400.0);
    down(&mut a, 100.0, 70.0);
    hover(&mut a, 70.0, 50.0);
    assert_eq!(a.offset(), [30.0, 20.0]);
    assert!(a.on_pointer(PointerEvent::Leave));
    hover(&mut a, 0.0, 0.0);
    assert_eq!(a.offset(), [30.0, 20.0]);
    // Outside the view nothing is taken.
    for (x, y) in [
        (5.0, 50.0),
        (215.0, 50.0),
        (50.0, 10.0),
        (50.0, 130.0),
        (f32::NAN, 50.0),
    ] {
        assert!(!down(&mut a, x, y));
    }
}

#[test]
fn wheel_and_keys_move_by_the_stated_steps_and_add_up() {
    // View 200 x 100, content 1000 x 1000: maxima 800 and 900, pages 160 (unused) and 60.
    let mut a = area(1000.0, 1000.0);
    let steps: [(KeyCode, [f32; 2]); 8] = [
        (KeyCode::Down, [0.0, 40.0]),
        (KeyCode::Right, [40.0, 40.0]),
        (KeyCode::PageDown, [40.0, 100.0]),
        (KeyCode::PageUp, [40.0, 40.0]),
        (KeyCode::Up, [40.0, 0.0]),
        (KeyCode::Left, [0.0, 0.0]),
        (KeyCode::End, [0.0, 900.0]),
        (KeyCode::Home, [0.0, 0.0]),
    ];
    for (key, want) in steps {
        assert!(a.on_key(key), "{key:?}");
        settle(&mut a);
        near(a.offset()[0], want[0]);
        near(a.offset()[1], want[1]);
    }
    for key in [
        KeyCode::Up,
        KeyCode::Left,
        KeyCode::PageUp,
        KeyCode::Home,
        KeyCode::Tab,
        KeyCode::Enter,
    ] {
        assert!(!a.on_key(key), "{key:?}");
    }
    // Two presses before a step add up.
    a.on_key(KeyCode::Down);
    a.step(0.01);
    a.on_key(KeyCode::Down);
    settle(&mut a);
    near(a.offset()[1], 80.0);
    for bad in [
        [0.0, 0.0],
        [f32::NAN, f32::INFINITY],
        [-10.0, f32::NEG_INFINITY],
    ] {
        assert!(!a.on_wheel(bad), "{bad:?}");
    }
    assert!(a.on_wheel([1e30, 10.0]));
    settle(&mut a);
    near(a.offset()[0], 800.0);
    near(a.offset()[1], 90.0);
    assert!(!a.on_wheel([10.0, 0.0]));
    assert!(a.on_wheel([10.0, 10.0]) && a.on_wheel([-10.0, 0.0]));
    // A tiny view still pages.
    let mut a = GlassScrollArea::new(UiRect::new(0.0, 0.0, 50.0, 30.0), [50.0, 500.0]);
    a.on_key(KeyCode::PageDown);
    settle(&mut a);
    near(a.offset()[1], 40.0);
}

#[test]
fn reveal_moves_as_little_as_possible() {
    // From offset (300, 300) with a 200 x 100 view.
    for (r, want) in [
        ((350.0, 320.0, 20.0, 20.0), [300.0, 300.0]),
        ((300.0, 300.0, 200.0, 100.0), [300.0, 300.0]),
        ((100.0, 320.0, 20.0, 20.0), [100.0, 300.0]),
        ((600.0, 320.0, 20.0, 20.0), [420.0, 300.0]),
        ((350.0, 50.0, 20.0, 20.0), [300.0, 50.0]),
        ((350.0, 700.0, 20.0, 20.0), [300.0, 620.0]),
        ((250.0, 250.0, 500.0, 500.0), [300.0, 300.0]),
        ((400.0, 500.0, 500.0, 500.0), [400.0, 500.0]),
        ((0.0, 0.0, 300.0, 200.0), [100.0, 100.0]),
        ((5000.0, -5000.0, 10.0, 10.0), [800.0, 0.0]),
    ] {
        let mut a = area(1000.0, 1000.0);
        a.scroll_to([300.0, 300.0]);
        settle(&mut a);
        a.reveal(UiRect::new(r.0, r.1, r.2, r.3));
        settle(&mut a);
        near(a.offset()[0], want[0]);
        near(a.offset()[1], want[1]);
        let v = a.visible();
        assert_eq!(
            [v.x, v.y, v.width, v.height],
            [a.offset()[0], a.offset()[1], 200.0, 100.0]
        );
    }
    let mut a = area(1000.0, 1000.0);
    a.reveal(UiRect {
        x: f32::NAN,
        y: f32::INFINITY,
        width: f32::MAX,
        height: 1.0,
    });
    settle(&mut a);
    assert_eq!(a.offset(), [0.0, 0.0]);
}

#[test]
fn bars_fade_a_second_after_the_last_movement() {
    let opacity = |a: &GlassScrollArea| a.lenses().first().map_or(0.0, |l| l.opacity);
    let mut a = area(200.0, 400.0);
    assert!(a.lenses().is_empty() && !a.step(0.01));
    a.on_wheel([0.0, 100.0]);
    settle_moving(&mut a);
    near(opacity(&a), 1.0);
    for _ in 0..200 {
        a.step(0.01);
    }
    assert!(a.lenses().is_empty() && !a.step(0.01));
    assert!(a.thumb(Vertical).is_some());
    // The fade itself, after an instant movement.
    let mut a = area(200.0, 400.0);
    down(&mut a, 100.0, 80.0);
    hover(&mut a, 100.0, 60.0);
    up(&mut a, 100.0, 60.0);
    a.scroll_to([0.0, 20.0]);
    a.step(0.001);
    near(opacity(&a), 1.0);
    let mut shown = Vec::new();
    for _ in 0..100 {
        a.step(0.05);
        shown.push(opacity(&a));
    }
    assert!(shown.windows(2).skip(20).all(|w| w[1] <= w[0]));
    assert!(shown.iter().any(|&o| o > 0.0 && o < 1.0));
    assert_eq!(shown[99], 0.0);
    // Held while the pointer is on the bar.
    assert!(hover(&mut a, 205.0, 60.0));
    for _ in 0..100 {
        a.step(0.05);
    }
    near(opacity(&a), 1.0);
    assert!(!a.step(0.05));
    assert!(a.on_pointer(PointerEvent::Leave));
    assert!(a.lenses().is_empty());
    let mut both = area(400.0, 400.0);
    both.on_wheel([10.0, 10.0]);
    both.step(0.01);
    assert_eq!(both.lenses().len(), 2);
}

#[test]
fn new_sizes_keep_or_reset_the_offset() {
    let mut a = area(1000.0, 1000.0);
    a.scroll_to([500.0, 500.0]);
    settle(&mut a);
    a.set_content([1000.0, 400.0]);
    assert_eq!(a.offset(), [500.0, 500.0]);
    settle(&mut a);
    near(a.offset()[1], 300.0);
    a.set_content([1000.0, 100.0]);
    assert_eq!(a.offset()[1], 0.0);
    assert!(a.thumb(Vertical).is_none());
    a.set_bounds(UiRect::new(0.0, 0.0, 2000.0, 100.0));
    assert_eq!(a.offset(), [0.0, 0.0]);
    a.set_content([f32::NAN, 500.0]);
    assert!(a.thumb(Horizontal).is_none() && a.thumb(Vertical).is_some());
    // A shrink ends a drag, of the thumb or of the content.
    for x in [205.0, 100.0] {
        let mut a = area(200.0, 400.0);
        hover(&mut a, x, 30.0);
        down(&mut a, x, 30.0);
        a.set_content([200.0, 50.0]);
        assert!(!hover(&mut a, x, 60.0) && !up(&mut a, x, 60.0));
        a.set_content([200.0, 400.0]);
        hover(&mut a, 100.0, 90.0);
        assert_eq!(a.offset(), [0.0, 0.0]);
    }
}

#[test]
fn odd_input_never_gives_anything_non_finite() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        0.0,
        -1.0,
        7.0,
        500.0,
    ];
    for p in odd {
        for q in odd {
            let raw = UiRect {
                x: p,
                y: q,
                width: q,
                height: p,
            };
            for mut a in [
                GlassScrollArea::new(raw, [p, q]),
                area(p, q),
                area(900.0, 900.0),
            ] {
                for (x, y) in [(205.0, 50.0), (50.0, 115.0), (p, q), (50.0, 50.0)] {
                    hover(&mut a, x, y);
                    down(&mut a, x, y);
                    hover(&mut a, q, p);
                    a.step(p);
                    a.on_wheel([p, q]);
                    a.reveal(raw);
                    a.scroll_to([q, p]);
                    up(&mut a, p, q);
                    a.step(0.01);
                }
                a.set_bounds(raw);
                a.set_content([q, p]);
                a.step(0.01);
                assert!(a.offset().iter().all(|o| o.is_finite()), "{p} {q}");
                assert!(a.lenses().len() <= 2);
                for axis in [Horizontal, Vertical] {
                    if let Some(t) = a.thumb(axis) {
                        assert!([t.x, t.y, t.width, t.height].iter().all(|v| v.is_finite()));
                    }
                }
            }
        }
    }
}
