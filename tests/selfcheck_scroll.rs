//! Attacks on `Scroller` through the public API.

use vitrum::{Scroller, rubber_band};

/// Fixed pseudo-random sequence, so that a failing seed can be run again.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn pick(&mut self, of: &[f32]) -> f32 {
        of[self.below(of.len() as u64) as usize]
    }
}

const FRAMES: [f32; 4] = [1.0 / 240.0, 1.0 / 60.0, 1.0 / 30.0, 0.25];

fn rest(s: &mut Scroller, label: &str) {
    for _ in 0..5_000 {
        if !s.step(1.0 / 60.0) {
            let at = s.offset();
            assert!(
                (0.0..=s.max_offset()).contains(&at),
                "{label}: rests at {at}"
            );
            assert!(
                !s.step(0.1) && s.offset() == at,
                "{label}: moves after rest"
            );
            return;
        }
    }
    panic!("{label}: never rests {s:?}");
}

/// Drags the content at `speed` px/s for 0.1 s and lets go.
fn flick(s: &mut Scroller, speed: f32, fps: u16) {
    s.begin_drag(0.0);
    for i in 1..=fps / 10 {
        s.drag_to(-speed * f32::from(i) / f32::from(fps));
        s.step(1.0 / f32::from(fps));
    }
    s.end_drag();
}

fn at(content: f32, viewport: f32, offset: f32) -> Scroller {
    let mut s = Scroller::new(content, viewport);
    s.scroll_to(offset);
    rest(&mut s, "setup");
    s
}

/// Random gestures. With `resize` the content also changes, and only then may the offset be more
/// than one viewport past a limit.
fn gestures(resize: bool) {
    let mut ran = 0;
    for seed in 1..=600_u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let viewport = r.pick(&[0.0, 30.0, 100.0, 400.0]);
        let mut s = Scroller::new(r.pick(&[0.0, 50.0, 401.0, 1000.0, 1500.0]), viewport);
        let mut pointer = 0.0;
        for op in 0..300 {
            let label = format!("seed {seed} op {op}");
            let before = s.offset();
            match r.below(10) {
                0 => {
                    s.begin_drag(pointer);
                    assert_eq!(s.offset(), before, "{label}: catch jumps");
                    s.drag_to(pointer);
                    assert!(
                        (s.offset() - before).abs() < 0.05,
                        "{label}: {before} {s:?}"
                    );
                }
                1 => {
                    pointer += r.pick(&[-900.0, -120.0, -7.0, 3.0, 80.0, 600.0]);
                    s.drag_to(pointer);
                }
                2 => s.end_drag(),
                3 => s.wheel(r.pick(&[-1e6, -120.0, -1.0, 0.0, 40.0, 120.0, 1e6])),
                4 => s.scroll_to(r.pick(&[-50.0, 0.0, 33.0, 700.0, 1e6])),
                5 if resize => {
                    let content = r.pick(&[0.0, 50.0, 400.0, 401.0, 700.0, 1000.0, 1500.0]);
                    s.set_extent(content, viewport);
                    // Movement closer to rest than the spring's 0.002 px may settle here.
                    let moved = (s.offset() - before).abs();
                    assert!(moved < 0.002, "{label}: set_extent moves");
                }
                _ => {
                    let dt = r.pick(&FRAMES);
                    let moving = s.step(dt);
                    // Far content after a shrink returns faster than any scroll.
                    let limit = if resize { 2e4 } else { 3e4 };
                    assert!(
                        (s.offset() - before).abs() <= limit * dt + 0.5,
                        "{label}: jump"
                    );
                    if !moving {
                        let shown = s.offset();
                        assert!(
                            (0.0..=s.max_offset()).contains(&shown),
                            "{label}: rests at {shown} {s:?}"
                        );
                    }
                }
            }
            assert!(s.offset().is_finite(), "{label}");
            if !resize {
                let range = -viewport - 0.01..=s.max_offset() + viewport + 0.01;
                assert!(range.contains(&s.offset()), "{label}: {s:?}");
            }
            ran += 1;
        }
        s.end_drag();
        rest(&mut s, &format!("seed {seed} end"));
    }
    assert_eq!(ran, 600 * 300);
}

#[test]
fn random_gestures_stay_within_one_viewport_and_come_to_rest() {
    gestures(false);
}

#[test]
fn random_gestures_with_changing_content_come_to_rest_inside() {
    gestures(true);
}

#[test]
fn content_growing_every_frame_does_not_disturb_the_movement() {
    let starts: [fn(&mut Scroller); 4] = [
        |s| s.scroll_to(90_000.0),
        |s| s.wheel(5_000.0),
        |s| flick(s, 9_000.0, 60),
        |s| flick(s, -40.0, 60),
    ];
    for (n, start) in starts.iter().enumerate() {
        for viewport in [30.0, 400.0] {
            let mut still = at(1e5, viewport, 2_000.0);
            start(&mut still);
            let mut growing = still.clone();
            for frame in 1..600 {
                growing.set_extent(1e5 + frame as f32 * 8.0, viewport);
                assert_eq!(
                    still.step(1.0 / 60.0),
                    growing.step(1.0 / 60.0),
                    "{n} {frame}"
                );
                let (a, b) = (still.offset(), growing.offset());
                assert!((a - b).abs() < 0.01, "{n} {viewport} {frame}: {a} {b}");
            }
        }
    }
}

#[test]
fn a_limit_moved_onto_moving_content_still_stops_it() {
    let mut ran = 0;
    for speed in [-12_000.0, -300.0, 300.0, 2_000.0, 12_000.0_f32] {
        for frames in [0, 1, 2, 7, 30, 90] {
            for nudge in [-0.001, 0.0, 0.001] {
                let mut s = at(100_000.0, 400.0, 30_000.0);
                flick(&mut s, speed, 60);
                for _ in 0..frames {
                    s.step(1.0 / 60.0);
                }
                // The new end sits on, just before or just after the shown offset.
                let end = s.offset() + nudge;
                s.set_extent(end + 400.0, 400.0);
                let max = s.max_offset();
                for _ in 0..2_000 {
                    s.step(1.0 / 60.0);
                    assert!(s.offset() <= max + 400.0, "{speed} {frames} {nudge}");
                }
                rest(&mut s, &format!("{speed} {frames} {nudge}"));
                if speed > 0.0 {
                    assert_eq!(s.offset(), max, "{speed} {frames} {nudge}");
                }
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 90);
}

#[test]
fn a_bounce_looks_the_same_at_any_frame_rate() {
    let mut ran = 0;
    for speed in [-15_000.0, -800.0, 800.0, 3_000.0, 15_000.0_f32] {
        for gap in [0.0, 5.0, 250.0] {
            // Released inside, `gap` px before the limit that the movement heads for.
            let travel = speed * 0.1;
            let start = if speed > 0.0 {
                3_600.0 - gap - travel
            } else {
                gap - travel
            };
            let mut shown = Vec::new();
            for fps in [30_u16, 60, 240] {
                let mut s = at(4_000.0, 400.0, start);
                flick(&mut s, speed, fps);
                // Offsets every 1/30 s after the release.
                let mut seen = Vec::new();
                for _ in 0..45 {
                    for _ in 0..fps / 30 {
                        s.step(1.0 / f32::from(fps));
                    }
                    seen.push(s.offset());
                }
                shown.push(seen);
            }
            for i in 0..45 {
                for other in &shown[1..] {
                    let (a, b) = (shown[0][i], other[i]);
                    assert!((a - b).abs() < 1.0, "{speed} {gap} {i}: {a} {b}");
                    ran += 1;
                }
            }
        }
    }
    assert_eq!(ran, 5 * 3 * 45 * 2);
}

#[test]
fn a_drag_is_a_function_of_the_pointer_alone() {
    let mut r = Rng(7);
    for (content, viewport) in [
        (1_000.0, 400.0),
        (100.0, 400.0),
        (400.0, 400.0),
        (9e4, 25.0),
    ] {
        for start in [0.0, 40.0, 1e9] {
            let mut s = at(content, viewport, start);
            let (from, max) = (s.offset(), s.max_offset());
            s.begin_drag(-250.0);
            for _ in 0..500 {
                let moved = r.below(3_000) as f32 - 1_500.0;
                s.drag_to(-250.0 - moved);
                let free = from + moved;
                let inside = free.clamp(0.0, max);
                let want = inside + rubber_band(free - inside, viewport);
                let shown = s.offset();
                assert!(
                    (shown - want).abs() < 0.02,
                    "{content} {start} {moved}: {shown}"
                );
            }
        }
    }
}

#[test]
fn a_bounce_caught_at_its_peak_can_still_be_dragged_back() {
    for (viewport, speed) in [(100.0, 4_000.0), (400.0, 10_000.0), (400.0, 20_000.0_f32)] {
        let mut s = at(10_000.0, viewport, 9_600.0 - speed * 0.1);
        flick(&mut s, speed, 60);
        let mut peak = s.clone();
        for _ in 0..600 {
            s.step(1.0 / 60.0);
            if s.offset() > peak.offset() {
                peak = s.clone();
            }
        }
        let caught = peak.offset();
        assert!(caught > peak.max_offset(), "{viewport} {speed}: no bounce");
        peak.begin_drag(0.0);
        peak.drag_to(viewport);
        let moved = caught - peak.offset();
        assert!(moved >= 0.15 * viewport, "{viewport} {speed}: {moved}");
    }
}
