//! Keyboard operation of `GlassCarousel`.

use vitrum::KeyCode;
use vitrum::components::{GlassCarousel, PointerEvent, UiRect};

const PAGE_KEYS: [KeyCode; 6] = [
    KeyCode::Right,
    KeyCode::Left,
    KeyCode::PageDown,
    KeyCode::PageUp,
    KeyCode::Home,
    KeyCode::End,
];
const OTHER_KEYS: [KeyCode; 10] = [
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::Char('a'),
    KeyCode::Char(' '),
];

fn carousel(pages: usize, at: usize) -> GlassCarousel {
    let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, 400.0, 200.0), pages);
    c.select(at);
    settle(&mut c);
    c
}

fn settle(c: &mut GlassCarousel) {
    for _ in 0..600 {
        c.step(1.0 / 60.0);
    }
}

fn same(a: &GlassCarousel, b: &GlassCarousel, what: &str) {
    assert_eq!(a.state(), b.state(), "{what}");
    assert_eq!(a.indicator_lens().x, b.indicator_lens().x, "{what}");
}

/// Both behave alike, frame by frame, until at rest.
fn lockstep(a: &mut GlassCarousel, b: &mut GlassCarousel, what: &str) {
    same(a, b, what);
    for _ in 0..240 {
        assert_eq!(a.step(1.0 / 60.0), b.step(1.0 / 60.0), "{what}");
        same(a, b, what);
    }
}

/// The page `key` leads to from `at`, if it is another one.
fn target(key: KeyCode, at: usize, pages: usize) -> Option<usize> {
    let page = match key {
        KeyCode::Right | KeyCode::PageDown => (at + 1) % pages,
        KeyCode::Left | KeyCode::PageUp => (at + pages - 1) % pages,
        KeyCode::Home => 0,
        KeyCode::End => pages - 1,
        _ => at,
    };
    (page != at).then_some(page)
}

/// The same action through the public setters.
fn by_setter(c: &mut GlassCarousel, key: KeyCode, pages: usize) {
    match key {
        KeyCode::Right | KeyCode::PageDown => c.next(),
        KeyCode::Left | KeyCode::PageUp => c.prev(),
        KeyCode::Home => c.select(0),
        KeyCode::End => c.select(pages - 1),
        _ => unreachable!(),
    }
}

#[test]
fn keys_act_like_the_setters_from_every_page() {
    for count in [0, 1, 2, 5] {
        let pages = count.max(1);
        for at in 0..pages {
            for key in PAGE_KEYS.into_iter().chain(OTHER_KEYS) {
                // At rest and while still sliding to `at`.
                for sliding in [false, true] {
                    let what = format!("{key:?} pages={count} at={at} sliding={sliding}");
                    let mut keyed = carousel(count, at);
                    if sliding {
                        keyed = carousel(count, pages - 1 - at);
                        keyed.select(at);
                        keyed.step(0.05);
                    }
                    let mut twin = keyed.clone();
                    let want = target(key, at, pages);
                    assert_eq!(keyed.on_key(key), want, "{what}");
                    if want.is_some() {
                        by_setter(&mut twin, key, pages);
                    }
                    lockstep(&mut keyed, &mut twin, &what);
                }
            }
        }
    }
}

#[test]
fn keys_do_not_overflow_on_the_largest_page_count() {
    let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, 400.0, 200.0), usize::MAX);
    let last = usize::MAX - 1;
    assert_eq!(c.on_key(KeyCode::Left), Some(last));
    assert_eq!(c.on_key(KeyCode::Right), Some(0));
    assert_eq!(c.on_key(KeyCode::End), Some(last));
    assert_eq!(c.on_key(KeyCode::End), None);
    assert_eq!(c.on_key(KeyCode::Home), Some(0));
}

fn down(c: &mut GlassCarousel, x: f32) {
    c.on_pointer(PointerEvent::Down { x, y: 100.0 });
}

fn mv(c: &mut GlassCarousel, x: f32) -> Option<usize> {
    c.on_pointer(PointerEvent::Move { x, y: 100.0 })
}

fn up(c: &mut GlassCarousel, x: f32) -> Option<usize> {
    c.on_pointer(PointerEvent::Up { x, y: 100.0 })
}

/// Holds the pointer: a press at `from`, then a move to `to`.
fn held(pages: usize, at: usize, from: f32, to: f32) -> GlassCarousel {
    let mut c = carousel(pages, at);
    down(&mut c, from);
    mv(&mut c, to);
    c.step(1.0 / 60.0);
    c
}

#[test]
fn a_key_that_changes_nothing_leaves_a_held_drag_alone() {
    // (pages, at, ignored page keys)
    let cases: [(usize, usize, &[KeyCode]); 3] = [
        (1, 0, &PAGE_KEYS),
        (3, 0, &[KeyCode::Home]),
        (3, 2, &[KeyCode::End]),
    ];
    for (pages, at, ignored) in cases {
        for &key in ignored.iter().chain(&OTHER_KEYS) {
            let what = format!("{key:?} pages={pages} at={at}");
            let mut keyed = held(pages, at, 200.0, 120.0);
            let mut twin = keyed.clone();
            assert_eq!(keyed.on_key(key), None, "{what}");
            same(&keyed, &twin, &what);
            assert_eq!(mv(&mut keyed, 40.0), mv(&mut twin, 40.0), "{what}");
            keyed.step(1.0 / 60.0);
            twin.step(1.0 / 60.0);
            assert_eq!(up(&mut keyed, 40.0), up(&mut twin, 40.0), "{what}");
            lockstep(&mut keyed, &mut twin, &what);
        }
    }
}

#[test]
fn a_page_key_cancels_a_held_drag() {
    // Press positions: the middle and both side zones; then moved past the slop or not.
    // A started drag counts from the page before the press, a press alone from the clicked one.
    for (from, to, at) in [
        (200.0, 80.0, 2),
        (350.0, 200.0, 2),
        (50.0, 250.0, 2),
        (350.0, 350.0, 3),
        (50.0, 50.0, 1),
    ] {
        for key in PAGE_KEYS {
            let what = format!("{key:?} from={from} to={to}");
            let mut keyed = held(5, 2, from, to);
            let page = target(key, at, 5).unwrap();
            let mut twin = keyed.clone();
            assert_eq!(keyed.on_key(key), Some(page), "{what}");
            by_setter(&mut twin, key, 5);
            assert_eq!(mv(&mut keyed, 390.0), None, "{what}");
            assert_eq!(up(&mut keyed, 10.0), None, "{what}");
            lockstep(&mut keyed, &mut twin, &what);
            settle(&mut keyed);
            assert_eq!(keyed.state(), (page, page as f32), "{what}");
        }
    }
}

#[test]
fn random_keys_and_pointer_events_stay_in_range() {
    let mut seed = 0x2545_f491_u64;
    let mut pick = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let xs = [-500.0, 10.0, 200.0, 390.0, 900.0, f32::NAN, f32::INFINITY];
    for width in [0.0, 400.0] {
        for pages in [0, 1, 2, 4] {
            let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, width, 200.0), pages);
            for _ in 0..3000 {
                let x = xs[pick(xs.len())];
                match pick(6) {
                    0 => {
                        let key = PAGE_KEYS[pick(PAGE_KEYS.len())];
                        let before = c.state().0;
                        let got = c.on_key(key);
                        assert_eq!(got, target(key, before, pages.max(1)));
                    }
                    1 => down(&mut c, x),
                    2 => _ = mv(&mut c, x),
                    3 => _ = up(&mut c, x),
                    4 => _ = c.on_pointer(PointerEvent::Leave),
                    _ => _ = c.step(1.0 / 60.0),
                }
                let (page, offset) = c.state();
                assert!(page < pages.max(1) && offset.is_finite());
                assert!(c.indicator_lens().x.is_finite());
            }
        }
    }
}
