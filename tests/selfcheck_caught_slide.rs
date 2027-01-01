//! A carousel caught while its pages still slide: only the pointer counts as finger speed.

use vitrum::components::{GlassCarousel, PointerEvent, UiRect};
use vitrum::{Deceleration, Momentum, VelocityTracker};

const Y: f32 = 100.0;
const PAGES: usize = 5;

fn settle(c: &mut GlassCarousel) {
    for _ in 0..4000 {
        if !c.step(1.0 / 120.0) {
            return;
        }
    }
    panic!("never settles: {:?}", c.state());
}

/// A carousel settled at `from`, then sliding towards `to` for `slid` seconds.
fn sliding(width: f32, from: usize, to: usize, slid: f32, dt: f32) -> GlassCarousel {
    let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, width, 200.0), PAGES);
    c.select(from);
    settle(&mut c);
    c.select(to);
    for _ in 0..(slid / dt).round() as usize {
        c.step(dt);
    }
    c
}

fn down(c: &mut GlassCarousel, x: f32) -> Option<usize> {
    c.on_pointer(PointerEvent::Down { x, y: Y })
}
fn mv(c: &mut GlassCarousel, x: f32) -> Option<usize> {
    c.on_pointer(PointerEvent::Move { x, y: Y })
}
fn up(c: &mut GlassCarousel, x: f32) -> Option<usize> {
    c.on_pointer(PointerEvent::Up { x, y: Y })
}

/// Speed in pages per second the spring goes on with, read over 0.1 ms.
fn launch(c: &GlassCarousel) -> f32 {
    let mut c = c.clone();
    let before = c.state().1;
    c.step(0.0001);
    let (page, after) = c.state();
    // A spring this close to its page and this slow snaps onto it: that is not a speed.
    if after == page as f32 && (after - before).abs() < 0.002 {
        return 0.0;
    }
    (after - before) / 0.0001
}

/// `held` still frames, then `moves` frames at `speed` px per second from `x`, then an Up.
fn flick(c: &mut GlassCarousel, x: f32, held: usize, moves: usize, speed: f32, dt: f32) -> f32 {
    for _ in 0..held {
        c.step(dt);
    }
    let mut at = x;
    for i in 1..=moves {
        at = x + speed * dt * i as f32;
        mv(c, at);
        c.step(dt);
    }
    let shown = c.state().1;
    up(c, at);
    assert_eq!(c.state().1, shown, "no jump");
    shown
}

/// Catches the slide and flicks. Returns 1 if the case could be judged.
///
/// With `held` frames before the move the 80 ms window holds the movement alone or with rest,
/// so the expected speed is a range; the page is checked where the whole range agrees.
fn check(c: &mut GlassCarousel, width: f32, to: usize, held: usize, speed: f32, dt: f32) -> usize {
    let name = format!(
        "width {width} to {to} held {held} speed {speed} dt {dt} {:?}",
        c.state()
    );
    let moves = (0.05 / dt).round() as usize;
    let caught = c.state().1;
    assert_eq!(down(c, 0.5 * width), None, "{name}");
    let shown = flick(c, 0.5 * width, held, moves, speed, dt);
    let end = (PAGES - 1) as f32;
    let full = -speed / width;
    let got = launch(c);
    // Never faster than the pointer, and never against it, past an end as well.
    assert!(
        got * full >= 0.0 || got.abs() < 0.3,
        "{name}: {got} against {full}"
    );
    assert!(got.abs() <= full.abs() + 0.3, "{name}: {got} over {full}");
    assert!(shown.is_finite(), "{name}");
    let page = c.state().0;
    assert!(page.abs_diff(to) <= 1, "{name}: {page}");
    settle(c);
    assert_eq!(c.state(), (page, page as f32), "{name}");
    // Past an end the resistance changes the speed, also for a drag that only starts there.
    let inside = 0.05..=end - 0.05;
    if !inside.contains(&shown) || !inside.contains(&caught) {
        return 0;
    }
    let window = (0.08 / dt + 1e-3).floor() as usize;
    let frames = window.min(held + moves);
    let want = full * moves.min(frames) as f32 / frames as f32;
    assert!(
        (got - want).abs() < 0.3,
        "{name}: leaves at {got}, want {want}"
    );
    let at = shown + Momentum::new(0.0, want * width, Deceleration::Fast).rest_position() / width;
    if (at - at.floor() - 0.5).abs() > 0.02 {
        let want = at.round().clamp(to as f32 - 1.0, to as f32 + 1.0);
        assert_eq!(page, want.clamp(0.0, end) as usize, "{name} at {shown}");
    }
    1
}

/// Slides in both directions, into the first page, into the last and in the middle.
const SLIDES: [(usize, usize); 6] = [(1, 0), (3, 4), (0, 1), (4, 3), (0, 4), (3, 1)];

#[test]
fn a_flick_on_a_sliding_page_counts_only_the_pointer() {
    let mut judged = 0;
    for width in [240.0, 400.0, 1200.0] {
        for fps in [30.0, 60.0, 240.0] {
            for (from, to) in SLIDES {
                for slid in [0.02, 0.05, 0.1, 0.25] {
                    for held in [0, 1, 2, 4] {
                        for speed in [-2000.0, -600.0, 600.0, 2000.0] {
                            let dt = 1.0 / fps;
                            let mut c = sliding(width, from, to, slid, dt);
                            judged += check(&mut c, width, to, held, speed, dt);
                        }
                    }
                }
            }
        }
    }
    assert!(judged > 2000, "{judged}");
}

#[test]
fn a_slide_caught_twice_counts_only_the_second_flick() {
    let mut judged = 0;
    for fps in [30.0, 60.0, 240.0] {
        for (from, to) in SLIDES {
            for wiggle in [-5.0, 0.0, 5.0] {
                for speed in [-1500.0, 1500.0] {
                    let dt = 1.0 / fps;
                    let mut c = sliding(400.0, from, to, 0.03, dt);
                    let mut free = c.clone();
                    assert_eq!(down(&mut c, 200.0), None);
                    mv(&mut c, 200.0 + wiggle);
                    c.step(dt);
                    free.step(dt);
                    assert_eq!(up(&mut c, 200.0 + wiggle), None);
                    c.step(dt);
                    free.step(dt);
                    assert_eq!(c.state(), free.state(), "{from}->{to} {wiggle}");
                    judged += check(&mut c, 400.0, to, 1, speed, dt);
                }
            }
        }
    }
    assert!(judged > 40, "{judged}");
}

#[test]
fn a_swipe_from_a_side_zone_of_sliding_pages_counts_only_the_pointer() {
    for fps in [30.0, 60.0, 240.0] {
        for (x, speed) in [
            (390.0, -1500.0),
            (10.0, 1500.0),
            (390.0, 900.0),
            (10.0, -900.0),
        ] {
            let dt = 1.0 / fps;
            let mut c = sliding(400.0, 1, 2, 0.04, dt);
            assert!(down(&mut c, x).is_some());
            let moves = (0.1 / dt).round() as usize;
            flick(&mut c, x, 3, moves, speed, dt);
            let want = -speed / 400.0;
            assert!(
                (launch(&c) - want).abs() < 0.3,
                "{fps} {x} {speed}: {}",
                launch(&c)
            );
        }
    }
}

/// Pages that overshoot an end, caught out there: still never faster than the pointer.
#[test]
fn a_catch_past_an_end_never_outruns_the_pointer() {
    let mut past = 0;
    for (start, out) in [(0, 1.0f32), (PAGES - 1, -1.0)] {
        for wait in 1..30u8 {
            for speed in [-3000.0, -400.0, 400.0, 3000.0] {
                let dt = 1.0 / 120.0;
                let mut c = sliding(400.0, start, start, 0.0, dt);
                // A fling towards the inside from past the end leaves the pages moving.
                down(&mut c, 200.0);
                flick(&mut c, 200.0, 0, 6, out * 3000.0, dt);
                for _ in 0..wait {
                    c.step(dt);
                }
                let shown = c.state().1;
                past += usize::from(!(0.0..=(PAGES - 1) as f32).contains(&shown));
                let to = c.state().0;
                check(&mut c, 400.0, to, 0, speed, dt);
            }
        }
    }
    assert!(past > 20, "{past}");
}

// Attack: random frames, catches and widths. The expected speed comes from a tracker that is
// fed with the pointer alone.

struct Random(u64);

impl Random {
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        from[(self.0 % from.len() as u64) as usize]
    }
}

#[derive(Default, Debug)]
struct Judged {
    resting: u32,
    exact: u32,
    pages: u32,
    resisted: u32,
    twice: u32,
}

/// One Down, some frames and an Up or Leave on whatever the pages are doing.
fn gesture(c: &mut GlassCarousel, width: f32, pages: usize, r: &mut Random, n: &mut Judged) {
    let (before, caught) = c.state();
    let zone = r.pick(&[0.05, 0.3, 0.5, 0.7, 0.95]);
    let down_x = zone * width;
    let mut free = c.clone();
    if zone > 0.75 {
        free.next();
    } else if zone < 0.25 {
        free.prev();
    }
    down(c, down_x);
    let dt = r.pick(&[
        1.0 / 30.0,
        1.0 / 60.0,
        1.0 / 144.0,
        1.0 / 240.0,
        0.005,
        0.02,
    ]);
    let frames = r.pick(&[0, 1, 2, 3, 4, 6, 12, 30]);
    // A step per frame: one direction or back and forth, from a tremble to a fast flick.
    let stride = r.pick(&[-150.0, -40.0, -7.0, -2.0, 2.0, 7.0, 40.0, 150.0f32]);
    let straight = r.pick(&[true, true, false]);
    let mut pointer = VelocityTracker::default();
    pointer.reset(0.0);
    let (mut x, mut started, mut time) = (down_x, false, 0.0);
    let (mut low, mut high) = (caught.min(c.state().1), caught.max(c.state().1));
    for _ in 0..frames {
        for _ in 0..r.pick(&[0, 1, 1, 1, 3]) {
            x += stride
                * if straight {
                    1.0
                } else {
                    r.pick(&[-1.0, 0.0, 1.0])
                };
            mv(c, x);
            started |= (x - down_x).abs() >= 6.0;
        }
        c.step(dt);
        free.step(dt);
        time += dt;
        pointer.push(dt, down_x - x);
        (low, high) = (low.min(c.state().1), high.max(c.state().1));
    }
    let shown = c.state().1;
    let name = format!(
        "width {width} pages {pages} zone {zone} dt {dt} frames {frames} stride {stride} {straight} caught {caught} at {shown}"
    );
    if r.pick(&[true, false]) {
        up(c, x);
    } else {
        c.on_pointer(PointerEvent::Leave);
    }
    if !started {
        assert_eq!(c.state(), free.state(), "{name}: a resting finger");
        n.resting += 1;
        return;
    }
    let (page, got) = (c.state().0, launch(c));
    assert_eq!(c.state().1, shown, "{name}: jump");
    assert!(page < pages && page.abs_diff(before) <= 1, "{name}: {page}");
    let speed = pointer.velocity();
    let want = (speed / width).clamp(-50.0, 50.0);
    let last = (pages - 1) as f32;
    let margin = 6.0 / width;
    if low >= margin && high <= last - margin {
        assert!(
            (got - want).abs() < 0.3,
            "{name}: leaves at {got}, want {want}"
        );
        n.exact += 1;
        let travel = Momentum::new(0.0, speed, Deceleration::Fast).rest_position();
        let at = shown + travel / width;
        if (at - at.floor() - 0.5).abs() > 0.02 {
            let target = at.round().clamp(before as f32 - 1.0, before as f32 + 1.0);
            assert_eq!(page, target.clamp(0.0, last) as usize, "{name}: {at}");
            n.pages += 1;
        }
    } else if straight && time >= 0.08 {
        // The samples from before the drag may be off by 6 px over the shortest window.
        let slack = 0.3 + 6.0 / 0.05 / width;
        assert!(got.abs() <= want.abs() + slack, "{name}: {got} over {want}");
        assert!(
            got * want >= 0.0 || got.abs() < slack,
            "{name}: {got} against {want}"
        );
        n.resisted += 1;
    }
}

#[test]
fn random_catches_follow_the_pointer_alone() {
    let mut r = Random(0x9e37_79b9_7f4a_7c15);
    let mut n = Judged::default();
    for _ in 0..60_000 {
        let width = r.pick(&[60.0, 240.0, 400.0, 1200.0, 5000.0]);
        let pages = r.pick(&[1, 2, 5, 9]);
        let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, width, 200.0), pages);
        let all = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        c.select(r.pick(&all));
        settle(&mut c);
        c.select(r.pick(&all));
        for _ in 0..r.pick(&[0, 1, 3, 6, 12, 40]) {
            c.step(1.0 / 120.0);
        }
        gesture(&mut c, width, pages, &mut r, &mut n);
        // Caught again while the pages still move from the first gesture.
        if r.pick(&[true, false]) {
            for _ in 0..r.pick(&[0, 1, 4, 10]) {
                c.step(1.0 / 120.0);
            }
            gesture(&mut c, width, pages, &mut r, &mut n);
            n.twice += 1;
        }
        settle(&mut c);
        assert_eq!(c.state().1, c.state().0 as f32);
    }
    assert!(
        n.resting > 5_000 && n.exact > 5_000 && n.pages > 5_000 && n.resisted > 2_000,
        "{n:?}"
    );
    assert!(n.twice > 20_000, "{n:?}");
}

/// Widths and positions no layout gives: nothing panics, and the offset stays finite.
#[test]
fn odd_widths_and_positions_of_a_caught_slide_stay_finite() {
    let odd = [
        0.0,
        -400.0,
        f32::NAN,
        f32::INFINITY,
        f32::MIN_POSITIVE,
        1e-3,
        1e30,
        f32::MAX,
    ];
    let xs = [f32::NAN, f32::INFINITY, f32::MIN, f32::MAX, -7.0, 7.0];
    for width in odd {
        for bad in xs {
            for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, 1e-30, 0.016, 1e9] {
                let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, width, 200.0), 3);
                c.select(2);
                c.step(0.03);
                down(&mut c, 0.5 * width);
                for x in [bad, 0.5 * width + 3.0, bad] {
                    mv(&mut c, x);
                    c.step(dt);
                    c.step(0.016);
                    assert!(c.state().1.is_finite(), "{width} {bad} {dt}");
                }
                up(&mut c, bad);
                c.step(0.016);
                let v = c.state().1;
                assert!(
                    v.is_finite() && (-1.0..=3.0).contains(&v),
                    "{width} {bad} {dt} {v}"
                );
                settle(&mut c);
            }
        }
    }
}
