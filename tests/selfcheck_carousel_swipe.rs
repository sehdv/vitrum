//! Swipe and flick behaviour of `GlassCarousel`.

use vitrum::components::{GlassCarousel, PointerEvent, UiRect};
use vitrum::{Deceleration, Momentum, rubber_band};

const W: f32 = 400.0;
const Y: f32 = 100.0;

fn carousel(width: f32, pages: usize, at: usize) -> GlassCarousel {
    let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, width, 200.0), pages);
    c.select(at);
    settle(&mut c);
    c
}

fn settle(c: &mut GlassCarousel) {
    for _ in 0..2000 {
        if !c.step(0.016) {
            return;
        }
    }
    panic!("never settles: {:?}", c.state());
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

/// Down at `from`, then a straight movement to `to` in `secs` at `fps`.
fn drag(c: &mut GlassCarousel, from: f32, to: f32, secs: f32, fps: f32) {
    down(c, from);
    let n = (secs * fps).round() as u16;
    for i in 1..=n {
        mv(c, from + (to - from) * f32::from(i) / f32::from(n));
        c.step(secs / f32::from(n));
    }
}

fn hold(c: &mut GlassCarousel, secs: f32) {
    for _ in 0..(secs * 100.0).round() as u16 {
        c.step(0.01);
    }
}

fn near(a: f32, b: f32, tol: f32) {
    assert!((a - b).abs() <= tol, "{a} != {b}");
}

#[test]
fn clicks_and_small_wiggles_behave_as_before() {
    // pages, start, x, y, Down result
    let cases = [
        (4, 1, 350.0, Y, Some(2)),
        (4, 1, 50.0, Y, Some(0)),
        (4, 3, 350.0, Y, Some(0)),
        (4, 0, 50.0, Y, Some(3)),
        (4, 1, 200.0, Y, None),
        (1, 0, 350.0, Y, Some(0)),
        (4, 1, 207.0 + 14.0, 189.0, Some(3)),
        (4, 3, 171.0, 189.0, Some(0)),
    ];
    for (pages, start, x, y, want) in cases {
        for wiggle in [0.0, 5.0, -5.9] {
            let mut c = carousel(W, pages, start);
            assert_eq!(c.on_pointer(PointerEvent::Down { x, y }), want, "{x}");
            let page = want.unwrap_or(start);
            assert_eq!(c.on_pointer(PointerEvent::Move { x: x + wiggle, y }), None);
            c.step(0.016);
            assert_eq!(c.on_pointer(PointerEvent::Up { x: x + wiggle, y }), None);
            settle(&mut c);
            assert_eq!(c.state(), (page, page as f32), "{x} {wiggle}");
        }
    }
}

#[test]
fn a_drag_starts_at_six_px_and_follows_the_pointer() {
    for width in [100.0, 400.0, 1600.0] {
        for dx in [6.0, -6.0, 0.3 * width, -0.3 * width] {
            let x = 0.5 * width;
            let mut c = carousel(width, 4, 1);
            down(&mut c, x);
            assert_eq!(mv(&mut c, x + dx), None);
            near(c.state().1, 1.0 - dx / width, 1e-5);
            // Back inside 6 px it is still the same drag.
            mv(&mut c, x + 1.0);
            near(c.state().1, 1.0 - 1.0 / width, 1e-5);
        }
    }
    let mut c = carousel(W, 4, 1);
    down(&mut c, 200.0);
    mv(&mut c, 205.9);
    c.on_pointer(PointerEvent::Move { x: 200.0, y: 190.0 });
    assert_eq!(c.state(), (1, 1.0));
    assert!(c.step(0.016), "a held pointer needs steps");
}

#[test]
fn a_swipe_from_a_side_zone_moves_one_page_only() {
    // start, from, to, page after Down, final page
    let cases = [
        (1, 390.0, 100.0, 2, 2),
        (1, 10.0, 300.0, 0, 0),
        (3, 390.0, 100.0, 0, 3),
        (0, 10.0, 300.0, 3, 0),
        (1, 350.0, 390.0, 2, 1),
    ];
    for (start, from, to, clicked, end) in cases {
        let mut c = carousel(W, 4, start);
        assert_eq!(down(&mut c, from), Some(clicked));
        c.step(0.05);
        let x = from + 8.0f32.copysign(to - from);
        assert_eq!(mv(&mut c, x), Some(start), "{from}");
        assert_eq!(c.state().0, start);
        let dx = x - from;
        let raw = start as f32 - dx / W;
        let over = if raw < 0.0 { raw } else { (raw - 3.0).max(0.0) };
        near(c.state().1, raw - over + rubber_band(over, 1.0), 1e-5);
        c.step(0.2);
        mv(&mut c, to);
        c.step(0.2);
        assert_eq!(up(&mut c, to), (end != start).then_some(end), "{from}");
        settle(&mut c);
        assert_eq!(c.state(), (end, end as f32));
    }
    // Without any Move, a far Up is a drag as well, and the net change is reported.
    let mut c = carousel(W, 4, 1);
    down(&mut c, 390.0);
    assert_eq!(up(&mut c, 380.0), Some(1));
}

#[test]
fn the_ends_resist_and_never_wrap() {
    for dx in [40.0, 400.0, 4000.0, 1e12, f32::MAX] {
        for (start, sign) in [(0, 1.0), (3, -1.0)] {
            let mut c = carousel(W, 4, start);
            down(&mut c, 200.0);
            mv(&mut c, sign * dx);
            let over = (sign * dx - 200.0) * sign / W;
            let want = start as f32 - sign * rubber_band(over.min(1e9), 1.0);
            // A small dx can lie on the near side of the Down point.
            if over > 0.0 {
                near(c.state().1, want, 1e-5);
                assert!((c.state().1 - start as f32).abs() <= 1.0);
                assert_eq!(up(&mut c, sign * dx), None);
                settle(&mut c);
                assert_eq!(c.state(), (start, start as f32));
            }
        }
    }
    let mut c = carousel(W, 1, 0);
    drag(&mut c, 200.0, 0.0, 0.05, 100.0);
    assert!(c.state().1 > 0.0);
    assert_eq!(up(&mut c, 0.0), None);
    settle(&mut c);
    assert_eq!(c.state(), (0, 0.0));
}

#[test]
fn release_picks_the_page_from_position_and_velocity() {
    // dx, seconds moving, seconds held, final page (start is 2 of 6)
    let cases = [
        (-100.0, 0.05, 0.0, 3),
        (100.0, 0.05, 0.0, 1),
        (-150.0, 0.5, 0.1, 2),
        (-250.0, 0.5, 0.1, 3),
        (250.0, 0.5, 0.1, 1),
        (-1200.0, 0.5, 0.1, 3),
        (1200.0, 0.05, 0.0, 1),
        (-40.0, 0.5, 0.0, 2),
    ];
    for (dx, secs, held, end) in cases {
        for fps in [40.0, 240.0] {
            for leave in [false, true] {
                let mut c = carousel(W, 6, 2);
                drag(&mut c, 200.0, 200.0 + dx, secs, fps);
                hold(&mut c, held);
                let got = if leave {
                    c.on_pointer(PointerEvent::Leave)
                } else {
                    up(&mut c, 200.0 + dx)
                };
                assert_eq!(got, (end != 2).then_some(end), "{dx} {secs} {fps}");
                assert_eq!(c.state().0, end);
                settle(&mut c);
                assert_eq!(c.state(), (end, end as f32));
            }
        }
    }
    // The threshold is the projection of momentum at the Fast rate.
    let v = 600.0;
    let rest = Momentum::new(0.0, v, Deceleration::Fast).rest_position();
    for (margin, end) in [(3.0, 1), (-3.0, 0)] {
        let dx = 0.5 * W - rest + margin;
        let mut c = carousel(W, 3, 0);
        down(&mut c, 300.0);
        mv(&mut c, 300.0 - dx + v * 0.05);
        c.step(0.05);
        mv(&mut c, 300.0 - dx);
        c.step(0.05);
        up(&mut c, 300.0 - dx);
        assert_eq!(c.state().0, end, "{margin}");
    }
}

#[test]
fn the_spring_takes_over_offset_and_velocity() {
    // start of 4 pages, dx
    for (start, dx) in [(1, -120.0), (1, 120.0), (0, 200.0), (3, -200.0)] {
        let mut c = carousel(W, 4, start);
        drag(&mut c, 200.0, 200.0 + dx, 0.05, 1000.0);
        let before = c.state().1;
        c.step(0.001);
        // Resisted past an end: the slope of the shown offset, not of the pointer.
        mv(&mut c, 200.0 + dx * 1.02);
        let speed = (c.state().1 - before) / 0.001;
        let mut c = carousel(W, 4, start);
        drag(&mut c, 200.0, 200.0 + dx, 0.05, 1000.0);
        up(&mut c, 200.0 + dx);
        assert_eq!(c.state().1, before, "no jump");
        c.step(0.0001);
        let got = (c.state().1 - before) / 0.0001;
        let past_end = !(0.0..=3.0).contains(&before);
        assert!(got * dx < 0.0, "{start} {dx} {got} {speed}");
        if past_end {
            assert!(got.abs() < 0.5 * dx.abs() / W / 0.05, "{got}");
        } else {
            near(got, -dx / W / 0.05, 0.3);
        }
    }
}

#[test]
fn a_grab_in_flight_or_past_an_end_does_not_jump() {
    for (from, to) in [(0, 3), (3, 0), (1, 2)] {
        let mut c = carousel(W, 4, from);
        c.select(to);
        c.step(0.03);
        down(&mut c, 200.0);
        c.step(0.03);
        let shown = c.state().1;
        mv(&mut c, 206.0);
        near(c.state().1, shown - 6.0 / W, 1e-4);
    }
    for start in [0, 3] {
        let out = if start == 0 { 500.0 } else { -100.0 };
        let mut c = carousel(W, 4, start);
        down(&mut c, 200.0);
        mv(&mut c, out);
        up(&mut c, out);
        c.step(0.02);
        let shown = c.state().1;
        assert!(shown != start as f32);
        down(&mut c, 200.0);
        let x = if start == 0 { 206.0 } else { 194.0 };
        mv(&mut c, x);
        near(c.state().1, shown, 0.01);
    }
}

#[test]
fn other_input_cancels_or_ends_a_drag() {
    for op in 0..3 {
        let mut c = carousel(W, 5, 2);
        down(&mut c, 200.0);
        mv(&mut c, 100.0);
        match op {
            0 => c.select(4),
            1 => c.next(),
            _ => c.prev(),
        }
        let page = [4, 3, 1][op];
        assert_eq!(mv(&mut c, 0.0), None);
        assert_eq!(up(&mut c, 0.0), None);
        settle(&mut c);
        assert_eq!(c.state(), (page, page as f32));
    }
    // A Down with the Up missing ends the old drag like Leave, wherever it lands.
    for (x, y, end) in [(200.0, Y, 2), (200.0, 900.0, 2), (350.0, Y, 3)] {
        let mut c = carousel(W, 5, 1);
        down(&mut c, 300.0);
        mv(&mut c, 40.0);
        assert_eq!(c.on_pointer(PointerEvent::Down { x, y }), Some(end));
        up(&mut c, x);
        settle(&mut c);
        assert_eq!(c.state(), (end, end as f32));
    }
}

#[test]
fn input_without_a_down_inside_does_nothing() {
    let outside = PointerEvent::Down { x: 900.0, y: Y };
    for first in [PointerEvent::Leave, outside] {
        let mut c = carousel(W, 4, 1);
        assert_eq!(c.on_pointer(first), None);
        assert_eq!(mv(&mut c, 20.0), None);
        assert_eq!(up(&mut c, 20.0), None);
        assert_eq!(c.on_pointer(PointerEvent::Leave), None);
        assert!(!c.step(0.016));
        assert_eq!(c.state(), (1, 1.0));
    }
}

#[test]
fn odd_widths_and_positions_stay_finite() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
    ];
    for width in [0.0, f32::MIN_POSITIVE, 1e-3, 1.0, 50.0, W, 1e30] {
        for bad in odd {
            let mut c = carousel(width, 4, 1);
            let mid = 0.5 * width;
            down(&mut c, mid);
            for x in [bad, mid - 7.0, bad, mid + 9.0, -bad, mid - 1e4] {
                mv(&mut c, x);
                c.step(0.01);
                assert!(c.state().1.is_finite(), "{width} {x}");
                assert!(c.indicator_lens().x.is_finite());
            }
            up(&mut c, bad);
            for _ in 0..100 {
                c.step(0.01);
                let v = c.state().1;
                assert!(
                    v.is_finite() && (-1.0..=4.0).contains(&v),
                    "{width} {bad} {v}"
                );
            }
            settle(&mut c);
            let page = c.state().0;
            assert_eq!(c.state().1, page as f32);
            if width == 0.0 {
                assert_eq!(page, 1);
            }
            c.select(3);
            settle(&mut c);
            assert_eq!(c.state(), (3, 3.0));
        }
    }
    let mut c = carousel(W, 4, 1);
    down(&mut c, f32::NAN);
    mv(&mut c, 0.0);
    assert_eq!(c.state(), (1, 1.0));
}

// Attack: many inputs against rules that hold whatever the input.

fn at(x0: f32, width: f32, pages: usize, start: usize) -> GlassCarousel {
    let mut c = GlassCarousel::new(UiRect::new(x0, 0.0, width, 200.0), pages);
    c.select(start);
    settle(&mut c);
    c
}

#[test]
fn every_swipe_moves_at_most_one_page_towards_the_drag() {
    let mut cases = 0;
    for (x0, width) in [(0.0, 400.0), (-500.0, 120.0), (1234.5, 1600.0)] {
        for pages in [1, 2, 5] {
            for start in [0, pages / 2, pages - 1] {
                for zone in [0.02, 0.26, 0.5, 0.74, 0.98] {
                    for travel in [-9.0, -1.4, -0.6, -0.2, -0.03, 0.03, 0.2, 0.6, 1.4, 9.0] {
                        for (secs, held) in [(0.04, 0.0), (0.3, 0.0), (0.3, 0.15)] {
                            let name = format!("{width} {pages} {start} {zone} {travel} {secs}");
                            let from = x0 + zone * width;
                            let dx: f32 = travel * width;
                            let dx = dx.abs().max(8.0).copysign(dx);
                            let mut c = at(x0, width, pages, start);
                            down(&mut c, from);
                            let mut last = start as f32;
                            for i in 1..=12u8 {
                                let moved = dx * f32::from(i) / 12.0;
                                mv(&mut c, from + moved);
                                c.step(secs / 12.0);
                                if moved.abs() < 6.0 {
                                    continue;
                                }
                                let v = c.state().1;
                                assert_eq!(c.state().0, start, "{name}");
                                assert!(v > -1.0 && v < pages as f32, "{name} {v}");
                                if i > 1 && (dx * f32::from(i - 1) / 12.0).abs() >= 6.0 {
                                    assert!((v - last) * dx <= 0.0, "{name} {last} {v}");
                                }
                                last = v;
                            }
                            hold(&mut c, held);
                            let shown = c.state().1;
                            let got = up(&mut c, from + dx);
                            near(c.state().1, shown, 0.0);
                            let end = c.state().0;
                            assert_eq!(got, (end != start).then_some(end), "{name}");
                            assert!(end < pages && end.abs_diff(start) <= 1, "{name} {end}");
                            assert!(
                                if dx < 0.0 { end >= start } else { end <= start },
                                "{name} {end}"
                            );
                            settle(&mut c);
                            assert_eq!(c.state(), (end, end as f32), "{name}");
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 3 * 3 * 3 * 5 * 10 * 3);
}

#[test]
fn random_input_keeps_every_rule() {
    let mut seed = 0x2545_f491_u64;
    let mut pick = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let xs = [
        -1e9,
        -900.0,
        -5.0,
        3.0,
        40.0,
        99.0,
        171.0,
        200.0,
        206.0,
        260.0,
        340.0,
        399.0,
        900.0,
        1e9,
        f32::NAN,
        f32::INFINITY,
        f32::MAX,
    ];
    let mut events = 0;
    for run in 0..4000 {
        let pages = 1 + pick(5);
        let width = [0.0, 1.0, 90.0, 400.0, 1e7][pick(5)];
        let mut c = carousel(width, pages, pick(pages));
        for _ in 0..60 {
            let x = xs[pick(xs.len())];
            let y = [100.0, 189.0, 900.0, f32::NAN][pick(4)];
            let before = c.state().0;
            let shown = c.state().1;
            let op = pick(9);
            let got = match op {
                0 => c.on_pointer(PointerEvent::Down { x, y }),
                1 | 2 => c.on_pointer(PointerEvent::Move { x, y }),
                3 => c.on_pointer(PointerEvent::Up { x, y }),
                4 => c.on_pointer(PointerEvent::Leave),
                5 | 6 => {
                    c.step([0.0, -1.0, 0.001, 0.016, 0.1, f32::NAN, 1e9][pick(7)]);
                    None
                }
                7 => {
                    c.next();
                    None
                }
                _ => {
                    c.prev();
                    None
                }
            };
            let (page, v) = c.state();
            let name = format!("run {run} width {width} pages {pages} op {op} x {x} y {y}");
            assert!(page < pages, "{name}");
            assert!(
                v.is_finite() && v >= -1.0 && v <= pages as f32,
                "{name} {v}"
            );
            assert!(c.indicator_lens().x.is_finite(), "{name}");
            match op {
                0 => assert!(got.is_none_or(|p| p == page) && (page == before || got.is_some())),
                1..=4 => assert_eq!(got, (page != before).then_some(page), "{name}"),
                _ => {}
            }
            // Releasing never moves what is on screen.
            if op == 4 {
                assert_eq!(v, shown, "{name}");
            }
            events += 1;
        }
        c.on_pointer(PointerEvent::Leave);
        settle(&mut c);
        assert_eq!(c.state().1, c.state().0 as f32, "run {run}");
    }
    assert_eq!(events, 4000 * 60);
}

#[test]
fn a_grab_at_any_moment_of_a_flight_does_not_jump() {
    for (from, to) in [(0, 1), (0, 4), (4, 0), (2, 3)] {
        for wait in 0..40u8 {
            for dx in [-6.0, 6.0] {
                let mut c = carousel(W, 5, from);
                c.select(to);
                c.step(f32::from(wait) * 0.008);
                down(&mut c, 200.0);
                c.step(0.008);
                let shown = c.state().1;
                mv(&mut c, 200.0 + dx);
                let raw = shown - dx / W;
                let over = raw - raw.clamp(0.0, 4.0);
                near(c.state().1, raw - over + rubber_band(over, 1.0), 2e-4);
            }
        }
    }
}

#[test]
fn broken_bounds_never_break_the_offset() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -400.0,
        0.0,
    ];
    for field in 0..4 {
        for bad in odd {
            let mut r = UiRect::new(0.0, 0.0, W, 200.0);
            *[&mut r.x, &mut r.y, &mut r.width, &mut r.height][field] = bad;
            let mut c = GlassCarousel::new(r, 3);
            for x in [200.0, 10.0, 390.0, bad] {
                down(&mut c, x);
                for to in [x - 300.0, x + 300.0] {
                    mv(&mut c, to);
                    c.step(0.01);
                    assert!(c.state().1.is_finite(), "{field} {bad} {x}");
                }
                up(&mut c, x);
                c.step(0.01);
                assert!(c.state().1.is_finite(), "{field} {bad} {x}");
            }
        }
    }
}
