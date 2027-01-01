//! Pattern transitions of `LookTransition`: relief fades out and in without a jump.

use vitrum::{GlassPattern, GlassPreset, LookParams, LookTransition, SurfaceRelief, ToneMode};

const PATTERNS: [GlassPattern; 11] = GlassPattern::ALL;
const DT: f32 = 1.0 / 60.0;

fn relief(pattern: GlassPattern, scale: f32, depth: f32, angle: f32) -> SurfaceRelief {
    SurfaceRelief::new(pattern, scale, depth, angle)
}

/// A look whose `frost` runs from 0 to 1, so `current().frost` reads the progress.
fn look(surface: SurfaceRelief, frost: f32) -> LookParams {
    LookParams {
        frost,
        surface,
        ..LookParams::from_preset(GlassPreset::Liquid)
    }
}

fn start(from: SurfaceRelief, to: SurfaceRelief) -> LookTransition {
    let mut tr = LookTransition::new(look(from, 0.0));
    tr.transition_to(look(to, 1.0));
    tr
}

/// Progress and relief of every frame, up to and including the settled one.
fn frames(from: SurfaceRelief, to: SurfaceRelief, dt: f32) -> Vec<(f32, SurfaceRelief)> {
    let mut tr = start(from, to);
    let mut out = vec![(0.0, tr.current().surface)];
    for _ in 0..100_000 {
        let moving = tr.step(dt);
        let now = tr.current();
        out.push((now.frost, now.surface));
        if !moving {
            assert_eq!(now.surface.to_gpu(), to.to_gpu());
            return out;
        }
    }
    panic!("never settled");
}

/// Asserts that two reliefs draw the same, comparing angles on the circle.
fn assert_draws(got: SurfaceRelief, want: SurfaceRelief, context: &str) {
    let (g, w) = (got.to_gpu(), want.to_gpu());
    let turn = (g[3] - w[3]).rem_euclid(std::f32::consts::TAU);
    assert!(
        g[0] == w[0]
            && (g[1] - w[1]).abs() < 1e-2
            && (g[2] - w[2]).abs() < 1e-4
            && turn.min(std::f32::consts::TAU - turn) < 1e-3,
        "{context}: got {got:?}, want {want:?}"
    );
}

#[test]
fn same_pattern_interpolates_scale_depth_and_angle() {
    // (from angle, to angle, signed turn)
    let turns = [
        (0.0, 90.0, 90.0),
        (350.0, 10.0, 20.0),
        (10.0, 350.0, -20.0),
        (0.0, 180.0, 180.0),
        (180.0, 0.0, 180.0),
        (-30.0, 750.0, 60.0),
    ];
    for pattern in PATTERNS {
        for (a, b, turn) in turns {
            for (d0, d1) in [(0.2, 0.9), (0.0, 0.6), (0.6, 0.0)] {
                for (t, got) in frames(
                    relief(pattern, 10.0, d0, a),
                    relief(pattern, 50.0, d1, b),
                    DT,
                ) {
                    let want = relief(pattern, 10.0 + 40.0 * t, d0 + (d1 - d0) * t, a + turn * t);
                    assert_draws(got, want, &format!("{pattern:?} {a}->{b} t={t}"));
                }
            }
        }
    }
}

#[test]
fn a_flat_side_fades_the_other_pattern_over_the_whole_transition() {
    for pattern in PATTERNS.into_iter().filter(|&p| p != GlassPattern::Smooth) {
        let full = relief(pattern, 60.0, 0.8, 40.0);
        let mut flats = vec![
            SurfaceRelief::SMOOTH,
            relief(GlassPattern::Smooth, f32::NAN, 0.9, 200.0),
            relief(GlassPattern::Smooth, 300.0, f32::INFINITY, -7.0),
        ];
        for other in PATTERNS.into_iter().filter(|&p| p != pattern) {
            flats.push(relief(other, 9.0, 0.0, 120.0));
            flats.push(relief(other, 9.0, -2.0, 120.0));
            flats.push(relief(other, 9.0, f32::NAN, 120.0));
        }
        for flat in flats {
            for (from, to, fade_in) in [(flat, full, true), (full, flat, false)] {
                for (t, got) in frames(from, to, DT) {
                    let depth = 0.8 * if fade_in { t } else { 1.0 - t };
                    let want = SurfaceRelief { depth, ..full };
                    assert_draws(got, want, &format!("{from:?} -> {to:?} t={t}"));
                }
            }
        }
    }
}

#[test]
fn two_patterns_swap_at_depth_zero_without_a_jump() {
    for a in PATTERNS.into_iter().filter(|&p| p != GlassPattern::Smooth) {
        for b in PATTERNS
            .into_iter()
            .filter(|&p| p != GlassPattern::Smooth && p != a)
        {
            let (from, to) = (relief(a, 14.0, 1.0, 10.0), relief(b, 90.0, 0.5, 300.0));
            for dt in [DT, 0.0005] {
                let all = frames(from, to, dt);
                for &(t, got) in &all {
                    let want = if t < 0.5 {
                        relief(a, 14.0, 1.0 - 2.0 * t, 10.0)
                    } else {
                        relief(b, 90.0, 0.5 * (2.0 * t - 1.0), 300.0)
                    };
                    assert_draws(got, want, &format!("{a:?} -> {b:?} t={t}"));
                }
                for pair in all.windows(2) {
                    let ((t0, x), (t1, y)) = (pair[0], pair[1]);
                    let bound = 2.0 * (t1 - t0) + 1e-4;
                    assert!((y.to_gpu()[2] - x.to_gpu()[2]).abs() <= bound);
                    if x.to_gpu()[0] != y.to_gpu()[0] && x.to_gpu()[2] != 0.0 {
                        assert!(x.to_gpu()[2] <= bound && y.to_gpu()[2] <= bound);
                    }
                }
            }
        }
    }
}

#[test]
fn retargeting_starts_from_the_current_relief() {
    use GlassPattern::{Fluted, Hammered, Rain, Smooth};
    let old = relief(Fluted, 20.0, 0.7, 15.0);
    let new = relief(Hammered, 80.0, 0.9, 200.0);
    let starts = [
        (old, new),
        (SurfaceRelief::SMOOTH, new),
        (old, SurfaceRelief::SMOOTH),
        (relief(Fluted, 20.0, 0.0, 0.0), new),
        (old, relief(Fluted, 90.0, 0.2, 100.0)),
    ];
    let targets = [
        old,
        new,
        SurfaceRelief::SMOOTH,
        relief(Rain, 40.0, 0.4, 90.0),
        relief(Rain, 40.0, 0.0, 90.0),
        relief(Smooth, 40.0, 0.4, 90.0),
    ];
    for (from, to) in starts {
        for steps in [0, 1, 4, 7, 10, 20, 40] {
            for target in targets {
                let mut tr = start(from, to);
                for _ in 0..steps {
                    tr.step(DT);
                }
                let before = tr.current().surface;
                tr.transition_to(look(target, 0.5));
                let context = format!("{from:?} -> {to:?} after {steps} -> {target:?}");
                assert_draws(tr.current().surface, before, &context);

                let mut last = before.to_gpu();
                while tr.step(DT) {
                    let now = tr.current().surface.to_gpu();
                    assert!((now[2] - last[2]).abs() < 0.25, "{context}");
                    last = now;
                }
                assert_eq!(tr.current(), look(target, 0.5), "{context}");
            }
        }
    }
}

#[test]
fn bad_endpoint_values_act_like_their_bounded_forms() {
    use GlassPattern::{Fluted, Hammered};
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    // (scale, depth, angle) and the same after to_gpu's fallbacks and bounds.
    let cases = [
        ((nan, nan, nan), (24.0, 0.0, 0.0)),
        ((inf, inf, inf), (24.0, 0.0, 0.0)),
        ((-inf, -inf, -inf), (24.0, 0.0, 0.0)),
        ((0.0, 7.0, 725.0), (4.0, 1.0, 5.0)),
        ((-5.0, 0.5, -10.0), (4.0, 0.5, 350.0)),
        (
            (f32::MAX, 0.5, 1e30),
            (400.0, 0.5, 1e30_f32.rem_euclid(360.0)),
        ),
        ((nan, 0.5, 30.0), (24.0, 0.5, 30.0)),
    ];
    let other = relief(Hammered, 50.0, 0.6, 100.0);
    let same = relief(Fluted, 50.0, 0.6, 100.0);
    for ((s, d, a), (bs, bd, ba)) in cases {
        let (bad, good) = (relief(Fluted, s, d, a), relief(Fluted, bs, bd, ba));
        for peer in [other, same, SurfaceRelief::SMOOTH] {
            for bad_is_target in [false, true] {
                let (mut x, mut y) = if bad_is_target {
                    (start(peer, bad), start(peer, good))
                } else {
                    (start(bad, peer), start(good, peer))
                };
                loop {
                    let (got, want) = (x.current(), y.current());
                    let s = got.surface;
                    // The settled look is the target itself, raw values included.
                    if got.frost < 0.999 {
                        assert!(
                            s.scale_px.is_finite()
                                && s.depth.is_finite()
                                && s.angle_deg.is_finite(),
                            "{bad:?} {peer:?}: {s:?}"
                        );
                    }
                    assert_draws(s, want.surface, &format!("{bad:?} {peer:?}"));
                    let moving = x.step(DT);
                    y.step(DT);
                    if !moving {
                        break;
                    }
                }
            }
        }
    }
}

#[test]
fn other_fields_interpolate_and_the_end_is_the_target() {
    let from = LookParams {
        tint: 0.1,
        refraction: 0.2,
        dispersion: 0.3,
        saturation: 0.4,
        rim_light: 0.5,
        grain: 0.6,
        tint_color: Some([0.0, 0.5, 1.0]),
        tone: ToneMode::Dark,
        ..look(relief(GlassPattern::Fluted, 20.0, 0.5, 0.0), 0.0)
    };
    let to = LookParams {
        tint: 0.9,
        refraction: 0.8,
        dispersion: 0.7,
        saturation: 1.6,
        rim_light: 0.1,
        grain: 0.0,
        tint_color: Some([1.0, 0.5, 0.0]),
        tone: ToneMode::Light,
        ..look(relief(GlassPattern::Rain, 2000.0, 3.0, 725.0), 1.0)
    };
    let mut tr = LookTransition::new(from);
    tr.transition_to(to);
    while tr.step(DT) {
        let now = tr.current();
        let t = now.frost;
        if t >= 0.999 {
            continue;
        }
        let pairs = [
            (now.tint, from.tint, to.tint),
            (now.refraction, from.refraction, to.refraction),
            (now.dispersion, from.dispersion, to.dispersion),
            (now.saturation, from.saturation, to.saturation),
            (now.rim_light, from.rim_light, to.rim_light),
            (now.grain, from.grain, to.grain),
        ];
        for (got, a, b) in pairs {
            assert!((got - (a + (b - a) * t)).abs() < 1e-5);
        }
        assert_eq!(now.tint_color, Some([t, 0.5, 1.0 - t]));
        assert_eq!(now.tone, if t < 0.5 { from.tone } else { to.tone });
    }
    assert_eq!(tr.current(), to);
}

/// Deterministic pseudo-random pick, so a failure replays.
fn pick<T: Copy>(seed: &mut u64, from: &[T]) -> T {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    from[(*seed >> 33) as usize % from.len()]
}

#[test]
fn chains_of_retargets_never_jump_and_land_on_the_target() {
    let scales = [f32::NAN, -1.0, 4.0, 24.0, 400.0, 9000.0];
    let depths = [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e-30, 0.3, 1.0, 5.0];
    let angles = [
        f32::NAN,
        -1e-10,
        0.0,
        10.0,
        179.9,
        180.0,
        350.0,
        -720.5,
        1e30,
    ];
    let step_counts = [0_u32, 1, 2, 30, 90, 130, 170, 250, 400, 100_000];
    // The spring moves at most 18 / e per second, and depth moves at most twice as fast.
    let dt = 0.001_f32;
    let bound = 2.0 * dt * 18.0 / std::f32::consts::E + 0.005;
    let mut seed = 7_u64;
    let (mut frames_seen, mut swaps) = (0_u32, 0_u32);
    for chain in 0..600 {
        let surface = |seed: &mut u64| {
            // Few patterns in most chains, so the same one repeats often.
            let patterns: &[GlassPattern] = if chain % 2 == 0 {
                &PATTERNS[..3]
            } else {
                &PATTERNS
            };
            relief(
                pick(seed, patterns),
                pick(seed, &scales),
                pick(seed, &depths),
                pick(seed, &angles),
            )
        };
        let first = surface(&mut seed);
        let mut tr = LookTransition::new(look(first, 0.5));
        let mut last = tr.current().surface.to_gpu();
        for leg in 0..6 {
            let target = look(surface(&mut seed), if leg % 2 == 0 { 0.0 } else { 1.0 });
            tr.transition_to(target);
            let mut steps = pick(&mut seed, &step_counts);
            if leg == 5 {
                steps = 100_000;
            }
            for step in 0..=steps {
                let moving = step == 0 || tr.step(dt);
                let now = tr.current().surface.to_gpu();
                let context = format!("chain {chain} leg {leg} step {step}: {last:?} -> {now:?}");
                assert!(now.iter().all(|v| v.is_finite()), "{context}");
                if last[0] != now[0] && last[2] != 0.0 && now[2] != 0.0 {
                    swaps += 1;
                    assert!(last[2] + now[2] <= bound, "{context}");
                } else {
                    assert!((now[2] - last[2]).abs() <= bound, "{context}");
                }
                if last[0] == now[0] && now[0] != 0.0 {
                    let turn = (now[3] - last[3]).rem_euclid(std::f32::consts::TAU);
                    assert!((now[1] - last[1]).abs() <= 396.0 * bound, "{context}");
                    assert!(
                        turn.min(std::f32::consts::TAU - turn) <= std::f32::consts::PI * bound,
                        "{context}"
                    );
                }
                last = now;
                frames_seen += 1;
                if !moving {
                    // Debug text, because NaN never equals itself.
                    assert_eq!(format!("{:?}", tr.current()), format!("{target:?}"));
                    break;
                }
            }
        }
    }
    assert!(frames_seen > 100_000 && swaps > 50, "{frames_seen} {swaps}");
}
