//! Keyboard operation of the pagination and scrollbar.

use vitrum::KeyCode;
use vitrum::components::{GlassPagination, PaginationAxis, PointerEvent, UiRect};

use KeyCode::{Down, End, Home, Left, PageDown, PageUp, Right, Up};
use PaginationAxis::{Horizontal, Vertical};

const KEYS: [KeyCode; 15] = [
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    KeyCode::Char('a'),
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Space,
    KeyCode::Backspace,
    KeyCode::Delete,
];

const DT: f32 = 1.0 / 60.0;

fn bounds(axis: PaginationAxis) -> UiRect {
    match axis {
        Horizontal => UiRect::new(10.0, 20.0, 120.0, 24.0),
        Vertical => UiRect::new(10.0, 20.0, 24.0, 120.0),
    }
}

/// A control at page `from`, settled there or still gliding towards it.
fn pager(
    axis: PaginationAxis,
    pages: usize,
    span: usize,
    from: usize,
    gliding: bool,
) -> GlassPagination {
    let mut pg = GlassPagination::new(bounds(axis), pages, 0).with_axis(axis);
    pg.set_visible_span(span);
    pg.go_to(from);
    for _ in 0..if gliding { 3 } else { 300 } {
        pg.step(DT);
    }
    pg
}

/// The page a key asks for, or `None` when this axis does not use the key.
fn wanted(axis: PaginationAxis, key: KeyCode, from: usize, last: usize) -> Option<usize> {
    let back = if axis == Horizontal { Left } else { Up };
    let forward = if axis == Horizontal { Right } else { Down };
    match key {
        k if k == back || k == PageUp => Some(from.saturating_sub(1)),
        k if k == forward || k == PageDown => Some((from + 1).min(last)),
        Home => Some(0),
        End => Some(last),
        _ => None,
    }
}

/// Everything a caller can see.
fn seen(pg: &GlassPagination) -> String {
    format!(
        "{} {} {} {} {:?}",
        pg.current(),
        pg.position(),
        pg.progress(),
        pg.stretch(),
        pg.lens_spec()
    )
}

#[track_caller]
fn assert_in_step(a: &mut GlassPagination, b: &mut GlassPagination, case: &str) {
    for frame in 0..40 {
        assert_eq!(seen(a), seen(b), "{case}, frame {frame}");
        assert_eq!(a.step(DT), b.step(DT), "{case}, frame {frame}");
    }
}

#[test]
fn every_key_matches_the_setter_and_the_pointer() {
    for axis in [Horizontal, Vertical] {
        for pages in [0, 1, 2, 5] {
            let total = pages.max(1);
            for span in [1, 2, total, total + 3] {
                let last = total - span.clamp(1, total);
                for from in 0..=last {
                    for (key, gliding) in KEYS.iter().flat_map(|&k| [(k, false), (k, true)]) {
                        let case = format!("{axis:?} {pages}/{span} at {from} {key:?} {gliding}");
                        let make = || pager(axis, pages, span, from, gliding);
                        let (mut keyed, mut twin) = (make(), make());
                        let page = wanted(axis, key, from, last);
                        let moved = page.filter(|&p| p != from);
                        assert_eq!(keyed.on_key(key), moved, "{case}");
                        if let Some(p) = moved {
                            twin.go_to(p);
                            if span == 1 {
                                let mut clicked = make();
                                let at = p as f32 / last as f32;
                                let b = bounds(axis);
                                let (x, y) = match axis {
                                    Horizontal => (b.x + b.width * at, b.y + b.height / 2.0),
                                    Vertical => (b.x + b.width / 2.0, b.y + b.height * at),
                                };
                                let down = PointerEvent::Down { x, y };
                                assert_eq!(clicked.on_pointer(down), moved, "{case}");
                                clicked.on_pointer(PointerEvent::Up { x, y });
                                let mut also = make();
                                also.on_key(key);
                                assert_in_step(&mut also, &mut clicked, &case);
                            }
                        }
                        assert_in_step(&mut keyed, &mut twin, &case);
                    }
                }
            }
        }
    }
}

#[test]
fn a_key_towards_an_end_already_reached_aligns_the_pill() {
    for (axis, back, forward) in [(Horizontal, Left, Right), (Vertical, Up, Down)] {
        for (scroll, end, keys) in [
            (0.4, 0, [Home, back, PageUp]),
            (-0.4, 4, [End, forward, PageDown]),
        ] {
            for key in keys {
                let mut pg = pager(axis, 5, 1, end, false);
                pg.scroll_by(scroll);
                for _ in 0..300 {
                    pg.step(DT);
                }
                assert!((pg.position() - end as f32).abs() > 0.3);
                assert_eq!(pg.on_key(key), None, "{axis:?} {key:?}");
                for _ in 0..300 {
                    pg.step(DT);
                }
                assert_eq!(pg.current(), end);
                assert!(
                    (pg.position() - end as f32).abs() < 0.01,
                    "{axis:?} {key:?}"
                );
            }
        }
    }
}

#[test]
fn keys_follow_changes_of_axis_and_page_count() {
    let mut pg = pager(Horizontal, 8, 1, 7, false);
    pg.set_pages(3);
    assert_eq!(pg.on_key(Right), None);
    assert_eq!(pg.on_key(Left), Some(1));
    pg.set_axis(Vertical);
    assert_eq!(pg.on_key(Left), None);
    assert_eq!(pg.on_key(Down), Some(2));
    for _ in 0..20 {
        pg.on_key(PageUp);
    }
    assert_eq!(pg.current(), 0);
}

#[test]
fn a_key_during_a_drag_leaves_the_drag_running() {
    let mut pg = pager(Horizontal, 5, 1, 0, false);
    let y = 32.0;
    pg.on_pointer(PointerEvent::Down { x: 70.0, y });
    assert_eq!(pg.on_key(Right), Some(3));
    assert_eq!(pg.on_pointer(PointerEvent::Move { x: 40.0, y }), Some(1));
    pg.on_pointer(PointerEvent::Up { x: 40.0, y });
    assert_eq!(pg.on_pointer(PointerEvent::Move { x: 130.0, y }), None);
    assert_eq!(pg.current(), 1);
}

fn settle(pg: &mut GlassPagination) {
    for _ in 0..400 {
        pg.step(DT);
    }
}

/// Any history of scrolls, drags, resizes and keys: a used key always leaves
/// the pill on the page it reports, an unused one touches nothing.
#[test]
fn keys_hold_after_any_history() {
    let mut seed = 0x2545_f491_u32;
    let mut roll = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % n) as usize
    };
    let mut keys = 0;
    for run in 0..300 {
        let axis = [Horizontal, Vertical][run % 2];
        let mut pg = pager(axis, roll(9), 1 + roll(4), 0, false);
        for op in 0..60 {
            match roll(7) {
                0 => pg.scroll_by([-1e9, -1.4, -0.4, 0.4, 0.5, 1.6, 1e9, f32::NAN][roll(8)]),
                1 => pg.set_progress(roll(101) as f32 / 100.0),
                2 => pg.set_pages(roll(9)),
                3 => pg.set_visible_span(roll(9)),
                4 => {
                    pg.step(DT);
                }
                _ => {
                    let key = KEYS[roll(15)];
                    let case = format!("run {run} op {op} {key:?}");
                    let last = pg.pages() - pg.visible_span();
                    let from = pg.current();
                    let page = wanted(axis, key, from, last);
                    let mut before = pg.clone();
                    assert_eq!(pg.on_key(key), page.filter(|&p| p != from), "{case}");
                    assert_eq!(pg.current(), page.unwrap_or(from), "{case}");
                    let mut after = pg.clone();
                    settle(&mut after);
                    if let Some(p) = page {
                        assert!((after.position() - p as f32).abs() < 0.01, "{case}");
                    } else {
                        settle(&mut before);
                        assert_eq!(seen(&before), seen(&after), "{case}");
                    }
                    keys += 1;
                }
            }
        }
    }
    assert!(keys > 4000, "{keys}");
}

#[test]
fn huge_page_counts_do_not_overflow() {
    for span in [1, 2, usize::MAX] {
        let mut pg = GlassPagination::new(bounds(Horizontal), usize::MAX, 0);
        pg.set_visible_span(span);
        let last = usize::MAX - span;
        for key in [End, Right, PageDown, Left, Right, Right, Home, Left, PageUp] {
            pg.on_key(key);
            assert!(pg.current() <= last, "{span} {key:?}");
        }
        assert_eq!(pg.current(), 0);
    }
}
