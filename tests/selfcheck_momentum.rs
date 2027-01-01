//! Attack on the momentum unit: references come from the spec, not from the code under test.

use vitrum::{Deceleration, Momentum, VelocityTracker, rubber_band};

const RATES: [(Deceleration, f64); 2] = [(Deceleration::Normal, 0.998), (Deceleration::Fast, 0.99)];
const LAUNCHES: [f32; 12] = [
    -20_000.0, -4321.0, -250.0, -5.01, -5.0, -1.0, 0.0, 4.99, 5.01, 37.0, 1800.0, 20_000.0,
];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % n
    }
}

/// (last - first) / time over the samples at most 80 ms old; `history` is oldest first.
fn reference_velocity(history: &[(f64, f64)]) -> f64 {
    let Some((&(_, last), _)) = history.split_last() else {
        return 0.0;
    };
    let (mut age, mut span, mut first) = (0.0, 0.0, last);
    for i in (1..history.len()).rev() {
        age += history[i].0;
        if age > 0.08 {
            break;
        }
        (span, first) = (age, history[i - 1].1);
    }
    if span > 0.0 {
        ((last - first) / span).clamp(-20_000.0, 20_000.0)
    } else {
        0.0
    }
}

#[test]
fn velocity_matches_a_full_history_under_random_input() {
    let mut rng = Rng(7);
    let mut tracker = VelocityTracker::default();
    let mut history: Vec<(f64, f64)> = Vec::new();
    let (mut moving, mut still) = (0, 0);
    for i in 0..200_000 {
        // Exact binary fractions, so both sides agree on the window edge.
        let dt = (8 + rng.below(90)) as f32 / 1024.0;
        let last = history.last().map_or(0.0, |s| s.1 as f32);
        let p = match rng.below(4) {
            0 => last,
            _ => last + (rng.below(801) as f32 - 400.0) / 4.0,
        };
        match rng.below(40) {
            0 => {
                tracker.reset(p);
                history = vec![(0.0, f64::from(p))];
            }
            1 => tracker.push(0.0, p + 1000.0),
            2 => tracker.push(-dt, p + 1000.0),
            3 => tracker.push(f32::NAN, p + 1000.0),
            4 => tracker.push(dt, f32::NEG_INFINITY),
            _ => {
                tracker.push(dt, p);
                history.push((f64::from(dt), f64::from(p)));
            }
        }
        let want = reference_velocity(&history) as f32;
        let got = tracker.velocity();
        assert!((got - want).abs() <= 0.01, "step {i}: {got} != {want}");
        if want == 0.0 {
            still += 1;
        } else {
            moving += 1;
        }
    }
    assert!(moving > 50_000 && still > 5_000, "{moving} {still}");
}

#[test]
fn rest_stops_the_velocity_at_80_ms_and_not_before() {
    let mut cases = 0;
    for fps in [
        25u16, 30, 50, 60, 100, 120, 144, 200, 240, 400, 500, 1000, 8000,
    ] {
        let dt = 1.0 / f32::from(fps);
        for speed in [-900.0, 15.0, 6000.0] {
            let mut t = VelocityTracker::default();
            t.reset(5000.0);
            let mut p = 5000.0;
            for i in 1..=200u16 {
                p = 5000.0 + speed * f32::from(i) * dt;
                t.push(dt, p);
            }
            let mut rested = 0.0;
            while rested < 0.1 {
                t.push(dt, p);
                rested += dt;
                let v = t.velocity();
                if rested >= 0.08 {
                    assert_eq!(v, 0.0, "{fps} fps, {speed}, rested {rested}");
                // shortcut: at 400 fps and up the 32 samples cover less than 80 ms.
                } else if rested + dt < 0.079 && fps <= 240 {
                    assert!(v * speed > 0.0, "{fps} fps, {speed}, rested {rested}: {v}");
                }
                cases += 1;
            }
        }
    }
    assert!(cases > 500, "{cases}");
}

#[test]
fn a_flick_comes_to_rest_at_the_same_place_at_any_frame_rate() {
    let mut cases = 0;
    for speed in [-12_000.0, -700.0, 90.0, 3000.0] {
        for (rate, _) in RATES {
            let rest = |fps: u16, held: f32| {
                let dt = 1.0 / f32::from(fps);
                let mut t = VelocityTracker::default();
                t.reset(100.0);
                let mut p = 100.0;
                for i in 1..=fps / 5 {
                    p = 100.0 + speed * f32::from(i) * dt;
                    t.push(dt, p);
                }
                if held > 0.0 {
                    t.push(held, p);
                }
                let mut m = Momentum::new(p, t.velocity(), rate);
                let release = p;
                while m.step(dt) {}
                (release, m.position())
            };
            let (release_slow, slow) = rest(30, 0.0);
            let (release_fast, fast) = rest(240, 0.0);
            // The two releases differ only by rounding of the positions.
            assert!((release_slow - release_fast).abs() < 0.01);
            assert!((slow - fast).abs() < 1.0, "{speed}: {slow} {fast}");
            for fps in [30, 240] {
                let (release, at) = rest(fps, 0.1);
                assert_eq!(release, at, "held still, {fps} fps, {speed}");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 8);
}

/// Position and time when the speed reaches 5 px per s, by summing small time slices.
fn integrate(v0: f64, r: f64) -> (f64, f64) {
    let h = 0.05; // ms
    let (mut ms, mut distance) = (0.0, 0.0);
    while (v0 * r.powf(ms)).abs() > 5.0 {
        distance += v0 / 1000.0 * r.powf(ms + h / 2.0) * h;
        ms += h;
    }
    (distance, ms / 1000.0)
}

#[test]
fn momentum_matches_integration_and_never_turns_or_overshoots() {
    let mut rng = Rng(11);
    let mut cases = 0;
    for v0 in LAUNCHES {
        for (rate, r) in RATES {
            let (distance, secs) = integrate(f64::from(v0), r);
            let start = -123.5;
            let mut m = Momentum::new(start, v0, rate);
            let rest = m.rest_position();
            let want = start + distance as f32;
            assert!((rest - want).abs() < 0.05, "{v0} {r}: {rest} != {want}");
            let (mut time, mut last, mut speed) = (0.0f64, start, v0.abs());
            let mut moving = secs > 0.0;
            for _ in 0..100_000 {
                let dt = match rng.below(8) {
                    0 => 0.0,
                    1 => -0.5,
                    2 => f32::NAN,
                    3 => f32::INFINITY,
                    n => n as f32 * 0.0037,
                };
                let before = m;
                let still_moving = m.step(dt);
                if dt.is_finite() && dt > 0.0 {
                    time += f64::from(dt);
                } else {
                    assert_eq!(m, before, "{v0} {dt}");
                }
                let (p, v) = (m.position(), m.velocity());
                assert!((p - last) * v0 >= 0.0, "{v0}: turned at {time}");
                assert!((rest - p) * v0 >= 0.0, "{v0}: overshot at {time}");
                assert!((p - last).abs() <= speed * 0.04, "{v0}: jumped at {time}");
                assert!(v.abs() <= speed, "{v0}: sped up at {time}");
                // Away from the stop time, which the slices only know to 0.05 ms.
                if (time - secs).abs() > 0.001 {
                    assert_eq!(still_moving, time < secs, "{v0} {r} at {time}");
                }
                if still_moving {
                    assert!(v.abs() >= 4.999 && v * v0 > 0.0, "{v0}: {v}");
                } else {
                    assert_eq!((p, v), (rest, 0.0), "{v0}");
                }
                (last, speed, moving) = (p, v.abs(), still_moving);
                if !moving && time > secs + 1.0 {
                    break;
                }
            }
            assert!(!moving, "{v0} never stopped");
            cases += 1;
        }
    }
    assert_eq!(cases, 24);
}

#[test]
fn hostile_values_never_leave_the_finite_range() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        1e20,
        -0.0,
        0.0,
        -7.0,
        0.016,
    ];
    let mut cases = 0;
    for a in odd {
        for b in odd {
            for c in odd {
                let mut t = VelocityTracker::default();
                t.reset(a);
                for (dt, p) in [(c, b), (0.01, a), (a, c), (c, a), (0.02, b)] {
                    t.push(dt, p);
                    let v = t.velocity();
                    assert!(v.is_finite() && v.abs() <= 20_000.0, "{a} {b} {c}: {v}");
                }
                for (rate, _) in RATES {
                    let mut m = Momentum::new(a, b, rate);
                    for dt in [c, c, 1.0] {
                        m.step(dt);
                        let out = [m.position(), m.velocity(), m.rest_position()];
                        assert!(out.iter().all(|x| x.is_finite()), "{a} {b} {c}: {out:?}");
                    }
                }
                let band = rubber_band(a, b);
                assert!(band.is_finite(), "{a} {b}: {band}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 1728);
}

#[test]
fn rubber_band_matches_the_formula_and_only_grows() {
    let mut cases = 0;
    for d in [1e-3f32, 0.7, 1.0, 320.0, 2160.0, 1e7, 1e30] {
        let mut last = 0.0;
        for step in 0..2000 {
            let x = d * 1.04f32.powi(step - 1000);
            // Past f32 range there is no finite drag to check.
            if x.is_finite() {
                let got = rubber_band(x, d);
                // b = d (1 - 1 / (0.55 x / d + 1)), rearranged so that it does not cancel.
                let want = 1.0 / (1.0 / f64::from(d) + 1.0 / (0.55 * f64::from(x)));
                assert!(
                    (f64::from(got) - want).abs() <= want * 1e-5,
                    "{x} {d}: {got} != {want}"
                );
                assert!(got >= last && got <= d && got <= x, "{x} {d}: {got}");
                assert_eq!(rubber_band(-x, d), -got, "{x} {d}");
                last = got;
                cases += 1;
            }
        }
    }
    assert!(cases > 10_000, "{cases}");
}
