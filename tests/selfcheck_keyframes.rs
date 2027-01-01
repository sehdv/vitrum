//! Attack tests for keyframe tracks and stagger delays.

use vitrum::{Easing, Keyframe, Keyframes, StaggerFrom, stagger_delay};

const CURVES: [Easing; 5] = [
    Easing::Linear,
    Easing::EaseOutCubic,
    Easing::EaseInOutCubic,
    Easing::EaseOutExpo,
    Easing::EaseOutQuint,
];

struct Rng(u64);

impl Rng {
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        from[(self.0 >> 33) as usize % from.len()]
    }
}

/// The spec's rules, written as a plain scan.
fn oracle(input: &[Keyframe], t: f64) -> f64 {
    let mut frames: Vec<Keyframe> = Vec::new();
    for f in input {
        if f.at_secs.is_finite() && f.value.is_finite() {
            let mut f = *f;
            f.at_secs = f.at_secs.max(0.0) + 0.0;
            let i = frames.iter().position(|g| g.at_secs > f.at_secs);
            frames.insert(i.unwrap_or(frames.len()), f);
        }
    }
    let held = frames.iter().rev().find(|f| f64::from(f.at_secs) <= t);
    let next = frames.iter().find(|f| f64::from(f.at_secs) > t);
    match (held, next) {
        (None, None) => 0.0,
        (None, Some(n)) => f64::from(n.value),
        (Some(h), None) => f64::from(h.value),
        (Some(h), Some(n)) => {
            let part = (t - f64::from(h.at_secs)) / (f64::from(n.at_secs) - f64::from(h.at_secs));
            let e = f64::from(n.easing.eval(part as f32));
            f64::from(h.value) * (1.0 - e) + f64::from(n.value) * e
        }
    }
}

#[test]
fn random_tracks_match_the_spec_scan() {
    let nan = f32::NAN;
    let inf = f32::INFINITY;
    let times = [
        -inf, -2.0, -0.0, 0.0, 1e-40, 0.25, 0.5, 1.0, 1.0, 2.0, 3.5, inf, nan,
    ];
    let values = [-inf, -7.5, -0.0, 0.0, 0.1, 3.0, 1000.0, inf, nan];
    let reads = [
        1e-40, 0.125, 0.25, 0.3, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 3.5, 9.0,
    ];
    let mut rng = Rng(7);
    let mut checked = 0;
    for _ in 0..4000 {
        let len = rng.pick(&[0, 1, 2, 3, 4, 8]);
        let input: Vec<Keyframe> = (0..len)
            .map(|_| Keyframe {
                at_secs: rng.pick(&times),
                value: rng.pick(&values),
                easing: rng.pick(&CURVES),
            })
            .collect();
        let fresh = Keyframes::new(&input);
        let duration = input
            .iter()
            .filter(|f| f.at_secs.is_finite() && f.value.is_finite())
            .fold(0.0_f32, |d, f| d.max(f.at_secs));
        assert_eq!(fresh.duration_secs(), duration, "{input:?}");
        let start = oracle(&input, 0.0) as f32;
        assert_eq!(fresh.value(), start, "{input:?}");
        for &secs in &reads {
            for repeat in [false, true] {
                let mut t = fresh.clone().looping(repeat);
                let running = t.step(secs);
                let d = f64::from(duration);
                let now = match (d > 0.0, repeat) {
                    (false, _) => 0.0,
                    (true, false) => f64::from(secs).min(d),
                    (true, true) => f64::from(secs) % d,
                };
                let want = oracle(&input, now);
                let got = f64::from(t.value());
                assert!(
                    (got - want).abs() <= 1e-4 * want.abs().max(1.0),
                    "{input:?} at {secs} repeat {repeat}: {got} != {want}"
                );
                let done = d == 0.0 || (!repeat && f64::from(secs) >= d);
                assert_eq!((t.is_done(), running), (done, !done), "{input:?} {secs}");
                t.restart();
                assert_eq!(t, fresh.clone().looping(repeat), "{input:?}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 4000 * reads.len() * 2);
}

#[test]
fn no_value_leaves_the_range_of_its_two_frames() {
    let values = [
        f32::MIN,
        -1e38,
        -0.1,
        0.0,
        0.1,
        0.7,
        1.0 / 3.0,
        1e38,
        f32::MAX,
    ];
    let mut checked = 0;
    for curve in CURVES {
        for a in values {
            for b in values {
                let ends = [(0.0, a), (1.0, b)].map(|(at_secs, value)| Keyframe {
                    at_secs,
                    value,
                    easing: curve,
                });
                let fresh = Keyframes::new(&ends);
                for i in 0..=2000 {
                    let secs = i as f32 / 2000.0;
                    let mut t = fresh.clone();
                    t.step(secs);
                    let v = t.value();
                    assert!(
                        v >= a.min(b) && v <= a.max(b),
                        "{curve:?} {a} -> {b} at {secs}: {v}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 5 * 9 * 9 * 2001);
}

#[test]
fn huge_steps_keep_the_phase_of_a_running_loop() {
    // 2^n mod 3 is 1 for even n and 2 for odd n.
    let ramp = [(0.0, 0.0), (3.0, 3.0)].map(|(at_secs, value)| Keyframe {
        at_secs,
        value,
        easing: Easing::Linear,
    });
    for n in 0..128 {
        for before in [0.0_f32, 0.25, 1.5, 2.75] {
            let mut t = Keyframes::new(&ramp).looping(true);
            t.step(before);
            assert!(t.step(2.0_f32.powi(n)));
            let want = (f64::from(before) + if n % 2 == 0 { 1.0 } else { 2.0 }) % 3.0;
            let got = f64::from(t.value());
            assert!((got - want).abs() < 1e-5, "2^{n} after {before}: {got}");
        }
    }
}

#[test]
fn many_small_steps_do_not_drift() {
    let ramp = [(0.0, 0.0), (1000.0, 1000.0)].map(|(at_secs, value)| Keyframe {
        at_secs,
        value,
        easing: Easing::Linear,
    });
    for repeat in [false, true] {
        let mut t = Keyframes::new(&ramp).looping(repeat);
        for _ in 0..512 * 600 {
            t.step(1.0 / 512.0);
        }
        assert_eq!(t.value(), 600.0, "repeat {repeat}");
    }
}

#[test]
fn switching_looping_after_a_run_stays_in_range() {
    let ramp = [(0.0, 0.0), (2.0, 2.0)].map(|(at_secs, value)| Keyframe {
        at_secs,
        value,
        easing: Easing::Linear,
    });
    let mut t = Keyframes::new(&ramp);
    t.step(5.0);
    let mut t = t.looping(true);
    assert!(!t.is_done() && t.step(0.5));
    assert_eq!(t.value(), 0.5);
    let mut t = t.looping(false);
    assert!(t.step(1.0));
    assert_eq!(t.value(), 1.5);
    assert!(!t.step(1.0));
    assert_eq!(t.value(), 2.0);
}

#[test]
fn stagger_matches_the_distance_rule_for_every_group() {
    let mut checked = 0;
    for count in 0..40_usize {
        for index in 0..45_usize {
            for step in [-1.0, 0.0, 0.125, 2.0, f32::NAN] {
                let i = index.min(count.saturating_sub(1)) as f64;
                let n = count as f64 - 1.0;
                let s = f64::from(if step > 0.0 { step } else { 0.0 });
                for (from, places) in [
                    (StaggerFrom::First, i),
                    (StaggerFrom::Last, n - i),
                    (StaggerFrom::Center, (i - n / 2.0).abs().floor()),
                ] {
                    let want = if count == 0 { 0.0 } else { places * s };
                    let got = f64::from(stagger_delay(index, count, step, from));
                    assert_eq!(got, want, "{index} of {count} step {step} {from:?}");
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 40 * 45 * 5 * 3);
    assert_eq!(stagger_delay(2, 3, f32::MAX, StaggerFrom::First), f32::MAX);
}
