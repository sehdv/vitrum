//! A spring far from zero comes to rest; every other step keeps its old bits.

use vitrum::{Spring1D, SpringRect};

const OMEGAS: [f32; 5] = [8.0, 16.0, 22.0, 28.0, 40.0];
const DTS: [f32; 5] = [
    1.0 / 30.0,
    1.0 / 60.0,
    1.0 / 144.0,
    1.0 / 240.0,
    1.0 / 1000.0,
];

/// The closed-form step as it was, without any coming to rest beyond `is_settled`.
fn old_step(s: &mut Spring1D, dt_secs: f32) -> bool {
    let dt = dt_secs.min(0.25);
    let w = s.omega;
    let x0 = s.value - s.target;
    let v0 = s.velocity;
    let exp = (-w * dt).exp();
    let new_x = (x0 + (v0 + w * x0) * dt) * exp;
    s.velocity = (v0 - (v0 + w * x0) * w * dt) * exp;
    s.value = s.target + new_x;
    if s.is_settled() {
        s.value = s.target;
        s.velocity = 0.0;
        false
    } else {
        true
    }
}

fn bits(s: &Spring1D) -> [u32; 2] {
    [s.value.to_bits(), s.velocity.to_bits()]
}

fn rests_within_5s(s: &mut Spring1D, dt: f32) -> bool {
    (0..(5.0 / dt) as u32).any(|_| !s.step(dt))
}

#[test]
fn comes_to_rest_at_any_distance_from_zero() {
    let mut failed = Vec::new();
    for size in [100.0_f32, 1000.0, 4095.0, 4097.0, 5000.0, 8191.0, 16000.0] {
        for target in [size, -size] {
            for start in [0.0, 2.0 * target] {
                for omega in OMEGAS {
                    for dt in DTS {
                        let mut s = Spring1D::new(start, omega);
                        s.set_target(target);
                        let rested = rests_within_5s(&mut s, dt);
                        if !rested || s.value.to_bits() != target.to_bits() || s.velocity != 0.0 {
                            failed.push(format!(
                                "{start}->{target} omega {omega} dt 1/{:.0}: value {} velocity {}",
                                1.0 / dt,
                                s.value,
                                s.velocity
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} cases:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn the_reported_stuck_state_comes_to_rest() {
    let mut s = Spring1D::new(4999.999, 22.0);
    s.set_target(5000.0);
    s.velocity = 0.011;
    assert!(rests_within_5s(&mut s, 1.0 / 240.0));
    assert_eq!((s.value, s.velocity), (5000.0, 0.0));
}

#[test]
fn a_rect_beyond_4096_comes_to_rest() {
    let mut r = SpringRect::new(0.0, 0.0, 40.0, 32.0, 8.0, 22.0);
    r.set_target(5000.0, 4500.0, 6000.0, 32.0, 8.0);
    assert!((0..1200).any(|_| !r.step(1.0 / 240.0)));
    assert!(r.is_settled());
    assert_eq!(
        (r.x.value, r.y.value, r.width.value),
        (5000.0, 4500.0, 6000.0)
    );
}

#[test]
fn a_step_that_misses_any_condition_is_the_old_step() {
    let ulp = |v: f32, n: i32| f32::from_bits((v.to_bits() as i32 + n) as u32);
    // 256 * EPSILON * 5000 = 0.1526 = 312.5 steps of 1/2048.
    let cases = [
        // name, value, target, velocity, dt, rests
        ("inside", ulp(5000.0, -312), 5000.0, 0.0, 1e-9, true),
        (
            "inside, negative",
            ulp(-5000.0, -312),
            -5000.0,
            0.0,
            1e-9,
            true,
        ),
        ("velocity below 1", 5000.0, 5000.0, 0.99, 1e-6, true),
        ("too far", ulp(5000.0, -313), 5000.0, 0.0, 1e-9, false),
        (
            "too far, negative",
            ulp(-5000.0, -313),
            -5000.0,
            0.0,
            1e-9,
            false,
        ),
        ("too fast", 5000.0, 5000.0, 1.01, 1e-6, false),
        ("velocity 100 at target", 5000.0, 5000.0, 100.0, 1e-6, false),
        (
            "velocity -100 at target",
            5000.0,
            5000.0,
            -100.0,
            1e-6,
            false,
        ),
        (
            "value changed",
            ulp(5000.0, -100),
            5000.0,
            0.5,
            1.0 / 60.0,
            false,
        ),
        ("target zero", 0.01, 0.0, 0.0, 1e-9, false),
        ("0 to 1, dt 1e-7", 0.0, 1.0, 0.0, 1e-7, false),
        ("0 to 1, dt 1e-9", 0.0, 1.0, 0.0, 1e-9, false),
        ("1 to 0, dt 1e-9", 1.0, 0.0, 0.0, 1e-9, false),
    ];
    for (name, value, target, velocity, dt, rests) in cases {
        let mut s = Spring1D::new(value, 22.0);
        s.set_target(target);
        s.velocity = velocity;
        let mut old = s;
        assert!(
            old_step(&mut old, dt),
            "{name}: the old step must still move"
        );
        assert_eq!(s.step(dt), !rests, "{name}");
        if rests {
            assert_eq!((s.value, s.velocity), (target, 0.0), "{name}");
        } else {
            assert_eq!(bits(&s), bits(&old), "{name}");
        }
    }
}

#[test]
fn small_springs_keep_the_old_bits() {
    let mut seed = 0x2545_f491_u32;
    let mut random = move |lo: f32, hi: f32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        lo + (hi - lo) * (seed as f32 / u32::MAX as f32)
    };
    for case in 0..4000 {
        let scale = [1.0, 100.0][case % 2];
        let mut s = Spring1D::new(random(-scale, scale), random(8.0, 40.0));
        s.set_target(random(-scale, scale));
        let mut old = s;
        for n in 0.. {
            assert!(n < 100_000, "case {case} never rests");
            let dt = random(0.001, 1.0 / 30.0);
            let (moving, expected) = (s.step(dt), old_step(&mut old, dt));
            assert_eq!(
                (moving, bits(&s)),
                (expected, bits(&old)),
                "case {case} step {n}"
            );
            if !moving {
                break;
            }
        }
    }
}

#[test]
fn a_bad_dt_changes_nothing() {
    let mut s = Spring1D::new(4999.999, 22.0);
    s.set_target(5000.0);
    s.velocity = 0.011;
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut t = s;
        assert!(t.step(dt), "dt {dt}");
        assert_eq!(t, s, "dt {dt}");
        assert!(!t.is_settled());
    }
}

// Attack: many states, judged by the old formula plus the three conditions.

/// Seeded xorshift, a float in `lo..hi`.
fn rng(mut seed: u32) -> impl FnMut(f32, f32) -> f32 {
    move |lo, hi| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        lo + (hi - lo) * (seed as f32 / u32::MAX as f32)
    }
}

/// One step must be the old one, or rest where all three conditions hold. Returns `true` for the latter.
fn check(start: Spring1D, dt: f32) -> bool {
    let (mut new, mut old) = (start, start);
    let (moving, old_moving) = (new.step(dt), old_step(&mut old, dt));
    let stuck = old_moving
        && old.value == start.value
        && (old.value - start.target).abs() <= 256.0 * f32::EPSILON * start.target.abs()
        && old.velocity.abs() < 1.0;
    if stuck {
        old.snap(start.target);
        old.velocity = 0.0;
    }
    assert_eq!(
        (moving, bits(&new)),
        (old_moving && !stuck, bits(&old)),
        "{start:?} dt {dt:e}"
    );
    stuck
}

#[test]
fn random_states_near_and_far_follow_the_rule() {
    let mut random = rng(0x9e37_79b9);
    let sizes = [0.0, 1e-3, 1.0, 100.0, 5000.0, 16000.0, 1e6, 1e20, f32::MAX];
    let (mut cases, mut stuck) = (0, 0);
    for size in sizes {
        for dt_max in [1e-9, 1e-6, 1e-3, 1.0 / 30.0, 1.0] {
            for speed in [0.0, 0.02, 1.5, 200.0] {
                for _ in 0..400 {
                    let target = size * random(-1.0, 1.0);
                    let reach = 256.0 * f32::EPSILON * target.abs();
                    let off = reach * random(-2.0, 2.0) + random(-0.01, 0.01) * random(0.0, 1.0);
                    let mut s = Spring1D::new(target + off, random(1.0, 200.0));
                    s.target = target;
                    s.velocity = speed * random(-1.0, 1.0);
                    stuck += u32::from(check(s, dt_max * random(0.1, 1.0)));
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 72_000);
    assert!(stuck > 1000, "only {stuck} states reached the new rule");
}

#[test]
fn odd_fields_follow_the_rule() {
    let odd = [
        0.0,
        -0.0,
        f32::MIN_POSITIVE,
        1.0,
        -1.0,
        5000.0,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    for value in odd {
        for target in odd {
            for velocity in odd {
                for dt in [1e-9, 1.0 / 60.0, 1.0] {
                    let mut s = Spring1D::new(0.0, 22.0);
                    (s.value, s.target, s.velocity) = (value, target, velocity);
                    check(s, dt);
                }
            }
        }
    }
}

#[test]
fn the_bounds_are_exact() {
    // At 4096 the reach is exactly 0.125, and floats above it are 1/2048 apart.
    let rest = |value: f32, velocity: f32, dt: f32| {
        let mut s = Spring1D::new(value, 22.0);
        s.target = 4096.0;
        s.velocity = velocity;
        !s.step(dt)
    };
    assert!(rest(4096.125, 0.0, 1e-9), "distance equal to the reach");
    assert!(
        !rest(4096.125 + 1.0 / 2048.0, 0.0, 1e-9),
        "one float further"
    );
    assert!(!rest(4096.0, 1.0, 1e-12), "velocity exactly 1");
    assert!(!rest(4096.0, -1.0, 1e-12), "velocity exactly -1");
    assert!(rest(4096.0, 1.0 - f32::EPSILON, 1e-12), "just below 1");
}

#[test]
fn uneven_frames_and_retargets_still_rest() {
    let mut random = rng(0x1234_5678);
    for case in 0..3000 {
        let mut s = Spring1D::new(random(-16000.0, 16000.0), random(8.0, 40.0));
        for _ in 0..3 {
            s.set_target(random(-16000.0, 16000.0));
            for _ in 0..(random(0.0, 40.0) as u32) {
                s.step(random(0.001, 1.0 / 30.0));
            }
        }
        s.velocity += random(-5000.0, 5000.0);
        let mut time = 0.0;
        loop {
            let dt = random(0.001, 1.0 / 30.0);
            if !s.step(dt) {
                break;
            }
            time += dt;
            assert!(time < 6.0, "case {case} still moving: {s:?}");
        }
        assert_eq!((s.value, s.velocity), (s.target, 0.0), "case {case}");
    }
}

#[test]
fn a_tiny_step_never_jumps_to_a_distant_target() {
    for target in [1.0_f32, -1.0, 0.5, 100.0, 5000.0, 16000.0] {
        for exponent in 4..13 {
            let dt = 10.0_f32.powi(-exponent);
            let mut s = Spring1D::new(0.0, 22.0);
            s.set_target(target);
            // At most 0.01 s of travel, far too short to arrive.
            for _ in 0..100 {
                assert!(s.step(dt), "0->{target} dt {dt:e} rested: {s:?}");
                assert!(s.value.abs() < 0.5 * target.abs(), "0->{target} dt {dt:e}");
            }
        }
    }
}
