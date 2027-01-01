//! Regression guards for motion: a carousel caught while its pages still slide.
#![allow(warnings, clippy::all)]

use vitrum::components::{GlassCarousel, PointerEvent, UiRect};

const Y: f32 = 100.0;

/// A carousel settled at `from`, sent to `to` and stepped `slid` times.
fn sliding(
    width: f32,
    pages: usize,
    from: usize,
    to: usize,
    slid: usize,
    dt: f32,
) -> GlassCarousel {
    let mut c = GlassCarousel::new(UiRect::new(0.0, 0.0, width, 200.0), pages);
    c.select(from);
    settle(&mut c);
    assert_eq!(c.state(), (from, from as f32));
    c.select(to);
    for _ in 0..slid {
        c.step(dt);
    }
    c
}

fn settle(c: &mut GlassCarousel) {
    for _ in 0..4000 {
        if !c.step(1.0 / 120.0) {
            return;
        }
    }
    panic!("never settles: {:?}", c.state());
}

/// Down in the middle, `held` still frames, then `moves` frames at `speed` px per second and an
/// Up at the last position. Returns the offset shown right before the Up.
fn swipe(c: &mut GlassCarousel, width: f32, held: usize, moves: usize, speed: f32, dt: f32) -> f32 {
    let mid = 0.5 * width;
    assert_eq!(c.on_pointer(PointerEvent::Down { x: mid, y: Y }), None);
    for _ in 0..held {
        c.step(dt);
    }
    let mut x = mid;
    for i in 1..=moves {
        x = mid + speed * dt * i as f32;
        c.on_pointer(PointerEvent::Move { x, y: Y });
        c.step(dt);
    }
    let shown = c.state().1;
    c.on_pointer(PointerEvent::Up { x, y: Y });
    shown
}

/// Px of travel left at the fast rate of 0.99 per ms, for 1 px per second of speed.
fn fast_rate() -> f64 {
    -1.0 / (1000.0 * 0.99f64.ln())
}

/// Pointer speed in px per second over the last 80 ms, in the three ways a swipe can be measured:
/// from its first moving frame, with the still frames before it as rest, and only from the
/// movement that passed 6 px.
fn pointer_speeds(still: usize, moves: usize, speed: f32, dt: f32) -> [f64; 3] {
    let window = (0.08 / f64::from(dt) + 1e-4).floor() as usize;
    let over = |rest: usize, moving: usize| {
        let frames = window.min(rest + moving);
        assert!(frames > 0);
        f64::from(speed) * moving.min(frames) as f64 / frames as f64
    };
    let start = (1..=moves)
        .find(|&i| (speed * dt * i as f32).abs() >= 6.0)
        .expect("the swipe passes 6 px");
    [over(0, moves), over(still, moves), over(1, moves - start)]
}

#[test]
fn a_flick_back_while_the_page_still_slides_goes_back() {
    let dt = 1.0 / 60.0;
    // The page slides from 0 to 1, the finger lands and flicks 50 px back towards 0.
    for (slid, held, moves, speed) in [(3, 2, 2, 1500.0), (2, 2, 2, 1000.0), (4, 1, 2, 800.0)] {
        let mut c = sliding(400.0, 3, 0, 1, slid, dt);
        let shown = swipe(&mut c, 400.0, held, moves, speed, dt);
        // Nearer to page 0 already, and moving towards it.
        assert!(shown > 0.0 && shown < 0.45, "{shown}");
        assert_eq!(c.state().0, 0, "flicked to the right at offset {shown}");
        settle(&mut c);
        assert_eq!(c.state(), (0, 0.0));
    }
}

/// A caught page leaves with the finger's speed and lands on the page nearest to offset plus
/// travel at the fast rate, at most one from the page before the Down. Offset and pointer speed
/// come from what a caller sees.
#[test]
fn every_catch_of_sliding_pages_follows_the_finger() {
    let (mut checked, mut still_pages, mut bad) = (0, 0, Vec::new());
    for width in [240.0f32, 400.0, 1200.0] {
        for fps in [30.0f32, 60.0, 144.0, 240.0] {
            let dt = 1.0 / fps;
            for (from, to) in [(0, 1), (1, 0), (2, 3), (3, 2), (0, 5), (7, 2), (3, 3)] {
                for slid_ms in [0.0f32, 20.0, 50.0, 90.0, 150.0, 300.0] {
                    for held in [0, 1, 2, 4, 30] {
                        for secs in [0.02f32, 0.05, 0.12] {
                            for speed in [-3000.0f32, -1000.0, -500.0, 500.0, 1000.0, 3000.0] {
                                let slid = (slid_ms / 1000.0 * fps).round() as usize;
                                let moves = ((secs * fps).round() as usize).max(1);
                                if (speed * dt * moves as f32).abs() < 6.5 {
                                    continue;
                                }
                                let mut c = sliding(width, 8, from, to, slid, dt);
                                let shown = swipe(&mut c, width, held, moves, speed, dt);
                                // Past an end the resistance changes the speed.
                                if !(0.05..=6.95).contains(&shown) {
                                    continue;
                                }
                                let got = c.state().0;
                                let name = format!(
                                    "width {width} fps {fps} {from}->{to} slid {slid} held {held} moves {moves} speed {speed} at {shown}"
                                );
                                let pages = pointer_speeds(held, moves, speed, dt)
                                    .map(|v| -v / f64::from(width));
                                let land = pages.map(|v| {
                                    let at = f64::from(shown) + v * fast_rate();
                                    let clear = (at - at.floor() - 0.5).abs() > 0.06;
                                    let page = at.round().clamp(to as f64 - 1.0, to as f64 + 1.0);
                                    (clear, page.clamp(0.0, 7.0) as usize)
                                });
                                let agree = land.iter().all(|&l| l == (true, land[0].1));
                                let mut wrong = agree && got != land[0].1;
                                // In 0.1 ms the spring itself changes the speed by less than 0.3.
                                c.step(0.0001);
                                let left = f64::from(c.state().1 - shown) / 0.0001;
                                let low = pages.iter().copied().fold(f64::MAX, f64::min) - 0.4;
                                let high = pages.iter().copied().fold(f64::MIN, f64::max) + 0.4;
                                wrong |= !(low..=high).contains(&left);
                                checked += 1;
                                still_pages += usize::from(from == to);
                                if wrong {
                                    bad.push(format!(
                                        "{name}: page {got}, want {land:?}; leaves at {left:.2} pages/s, want {low:.2}..{high:.2}"
                                    ));
                                }
                                settle(&mut c);
                                assert_eq!(c.state(), (got, got as f32), "{name}");
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        checked > 20_000 && still_pages > 2_000,
        "{checked} {still_pages}"
    );
    assert!(
        bad.is_empty(),
        "{} of {checked} wrong, first: {:#?}",
        bad.len(),
        &bad[..bad.len().min(6)]
    );
}

/// Pages at rest before the Down: the nearest cases that are right already.
#[test]
fn keeps_swipes_of_resting_pages() {
    for fps in [30.0f32, 60.0, 240.0] {
        let dt = 1.0 / fps;
        for held in [0, 1, 30] {
            for (speed, want) in [(1500.0, 2), (-1500.0, 4), (150.0, 3), (-150.0, 3)] {
                let mut c = sliding(400.0, 8, 3, 3, 0, dt);
                let moves = (0.1 * fps).round() as usize;
                let shown = swipe(&mut c, 400.0, held, moves, speed, dt);
                let name = format!("fps {fps} held {held} speed {speed}");
                assert!(
                    (shown - (3.0 - speed * 0.1 / 400.0)).abs() < 1e-3,
                    "{name} {shown}"
                );
                assert_eq!(c.state(), (want, shown), "{name}");
                settle(&mut c);
                assert_eq!(c.state(), (want, want as f32), "{name}");
            }
        }
    }
}

/// A Down without a swipe does not stop the pages: they arrive where they were going.
#[test]
fn keeps_sliding_under_a_still_finger() {
    for (from, to) in [(0, 1), (1, 0), (0, 5), (7, 2)] {
        for slid in [0, 1, 3, 8] {
            let dt = 1.0 / 60.0;
            let mut c = sliding(400.0, 8, from, to, slid, dt);
            let mut free = c.clone();
            assert_eq!(c.on_pointer(PointerEvent::Down { x: 200.0, y: Y }), None);
            for _ in 0..4 {
                c.step(dt);
                free.step(dt);
                c.on_pointer(PointerEvent::Move { x: 203.0, y: Y });
                assert_eq!(c.state(), free.state(), "{from}->{to} slid {slid}");
            }
            assert_eq!(c.on_pointer(PointerEvent::Up { x: 203.0, y: Y }), None);
            settle(&mut c);
            assert_eq!(c.state(), (to, to as f32), "{from}->{to} slid {slid}");
        }
    }
}
