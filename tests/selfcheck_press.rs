//! Press deformation: the unit's formulas and limits, checked through the public API.

use vitrum::{LensSpec, PressDeform};

const DT: f32 = 1.0 / 60.0;

fn lens(width: f32, height: f32, corner_radius: f32) -> LensSpec {
    let mut spec = LensSpec::capsule(100.0, 50.0, width, height).with_tint(0.2, 0.4, 0.6, 0.5);
    spec.corner_radius = corner_radius;
    spec
}

fn bits(s: LensSpec) -> [u32; 12] {
    let t = s.tint_rgba;
    [
        s.x,
        s.y,
        s.width,
        s.height,
        s.corner_radius,
        s.opacity,
        s.refraction_boost,
        s.rim_boost,
        t[0],
        t[1],
        t[2],
        t[3],
    ]
    .map(f32::to_bits)
}

fn odd_specs() -> Vec<LensSpec> {
    let mut negative_zero = lens(80.0, 40.0, 8.0);
    (
        negative_zero.x,
        negative_zero.y,
        negative_zero.corner_radius,
    ) = (-0.0, -0.0, -0.0);
    let mut empty = lens(80.0, 40.0, 8.0);
    (empty.width, empty.height) = (0.0, 0.0);
    let mut inverted = lens(80.0, 40.0, 8.0);
    (inverted.width, inverted.height) = (-30.0, -20.0);
    let mut huge = lens(80.0, 40.0, 8.0);
    (huge.x, huge.y, huge.width, huge.height) = (f32::MAX, -f32::MAX, f32::MAX, f32::MAX);
    huge.corner_radius = f32::MAX;
    vec![
        lens(80.0, 40.0, 8.0),
        lens(300.0, 200.0, 9999.0),
        negative_zero,
        empty,
        inverted,
        huge,
    ]
}

/// Steps long enough for any spring to settle.
fn settle(press: &mut PressDeform) {
    for _ in 0..240 {
        press.step(DT);
    }
    assert!(!press.step(DT), "still moving");
}

fn pressed(at: [f32; 2]) -> PressDeform {
    let mut press = PressDeform::new();
    press.press(at);
    settle(&mut press);
    press
}

fn assert_shape(got: LensSpec, want: [f32; 5], label: &str) {
    let got = [got.x, got.y, got.width, got.height, got.corner_radius];
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 0.05, "{label}: {got:?} != {want:?}");
    }
}

#[test]
fn at_rest_the_spec_is_unchanged_bit_for_bit() {
    let mut stepped = PressDeform::new();
    settle(&mut stepped);
    let mut not_stepped = PressDeform::new();
    not_stepped.press([1.0, -1.0]);
    let mut released = pressed([1.0, -1.0]);
    released.release();
    settle(&mut released);

    let states = [
        ("new", PressDeform::new()),
        ("default", PressDeform::default()),
        ("stepped", stepped),
        ("pressed, not stepped", not_stepped),
        ("centre", pressed([0.0, 0.0])),
        ("released", released),
    ];
    for (name, state) in states {
        for spec in odd_specs() {
            assert_eq!(bits(state.apply(spec)), bits(spec), "{name}: {spec:?}");
        }
    }
}

#[test]
fn fully_pressed_shape_follows_the_formulas() {
    // (width, height, radius, at, [x, y, width, height, radius])
    let cases = [
        // s = 6.8
        (80.0, 40.0, 8.0, [1.0, 0.0], [100.0, 50.0, 86.8, 40.0, 8.0]),
        (80.0, 40.0, 8.0, [-1.0, 0.0], [93.2, 50.0, 86.8, 40.0, 8.0]),
        (80.0, 40.0, 8.0, [0.0, 1.0], [100.0, 50.0, 80.0, 46.8, 8.0]),
        (80.0, 40.0, 8.0, [0.0, -1.0], [100.0, 43.2, 80.0, 46.8, 8.0]),
        (80.0, 40.0, 8.0, [1.0, 1.0], [100.0, 50.0, 86.8, 46.8, 9.7]),
        (
            80.0,
            40.0,
            8.0,
            [-0.5, 0.25],
            [96.6, 50.0, 83.4, 41.7, 8.425],
        ),
        // capped at s = 12
        (
            300.0,
            200.0,
            20.0,
            [1.0, -1.0],
            [100.0, 38.0, 312.0, 212.0, 23.0],
        ),
        // small lens, s = 1.7
        (
            10.0,
            30.0,
            2.0,
            [1.0, 1.0],
            [100.0, 50.0, 11.7, 31.7, 2.425],
        ),
        // the radius limit cuts only the added part
        (
            80.0,
            40.0,
            23.0,
            [1.0, 1.0],
            [100.0, 50.0, 86.8, 46.8, 23.4],
        ),
        (
            80.0,
            40.0,
            9999.0,
            [1.0, 1.0],
            [100.0, 50.0, 86.8, 46.8, 9999.0],
        ),
    ];
    for (w, h, r, at, want) in cases {
        let spec = lens(w, h, r);
        let got = pressed(at).apply(spec);
        assert_shape(got, want, &format!("{w}x{h} r{r} at {at:?}"));
        assert_eq!(bits(got)[5..], bits(spec)[5..], "opacity, boosts, tint");
    }
}

#[test]
fn the_side_opposite_the_touch_stays_put_while_moving() {
    let spec = lens(80.0, 40.0, 8.0);
    for at in [[1.0, 1.0], [-1.0, -1.0], [0.3, -0.7]] {
        let mut press = PressDeform::new();
        press.press(at);
        for _ in 0..40 {
            press.step(DT);
            let got = press.apply(spec);
            for (a, pos, size, old_pos, old_size) in [
                (at[0], got.x, got.width, spec.x, spec.width),
                (at[1], got.y, got.height, spec.y, spec.height),
            ] {
                let drift = if a > 0.0 {
                    pos - old_pos
                } else {
                    (pos + size) - (old_pos + old_size)
                };
                assert!(drift.abs() < 1e-3, "{at:?}: {got:?}");
                assert!(size >= old_size);
            }
        }
    }
}

#[test]
fn press_and_release_use_their_own_springs() {
    let spec = lens(300.0, 200.0, 20.0);
    let dt = 0.05_f32;
    let left = |omega: f32| (1.0 + omega * dt) * (-omega * dt).exp();

    let mut press = PressDeform::new();
    press.press([1.0, 0.0]);
    assert!(press.step(dt));
    let grown = press.apply(spec).width - spec.width;
    assert!((grown - 12.0 * (1.0 - left(28.0))).abs() < 1e-3, "{grown}");

    settle(&mut press);
    press.release();
    assert!(press.step(dt));
    let grown = press.apply(spec).width - spec.width;
    assert!((grown - 12.0 * left(18.0)).abs() < 1e-3, "{grown}");
}

#[test]
fn moving_the_touch_glides_to_the_new_point() {
    let spec = lens(300.0, 200.0, 20.0);
    let mut press = pressed([1.0, 0.0]);
    let before = press.apply(spec);
    press.press([-1.0, 0.0]);
    assert_eq!(bits(press.apply(spec)), bits(before), "no jump");
    assert!(press.step(DT));
    let mut last = press.apply(spec).x;
    assert!((last - before.x).abs() < 3.0, "jumped to {last}");
    while press.step(DT) {
        let x = press.apply(spec).x;
        assert!(x <= last + 1e-3, "went back: {last} -> {x}");
        last = x;
    }
    assert_shape(press.apply(spec), [88.0, 50.0, 312.0, 200.0, 20.0], "left");
}

#[test]
fn frame_rate_does_not_change_the_motion() {
    let spec = lens(300.0, 200.0, 20.0);
    let run = |fps: u16| {
        let mut press = PressDeform::new();
        press.press([1.0, 1.0]);
        for _ in 0..fps / 10 {
            press.step(1.0 / f32::from(fps));
        }
        let held = press.apply(spec);
        press.release();
        for _ in 0..fps * 2 {
            press.step(1.0 / f32::from(fps));
        }
        assert_eq!(bits(press.apply(spec)), bits(spec), "{fps} fps at rest");
        held
    };
    let slow = run(30);
    let fast = run(240);
    assert_shape(
        slow,
        [fast.x, fast.y, fast.width, fast.height, fast.corner_radius],
        "30 vs 240",
    );
}

#[test]
fn hostile_touch_points_are_clamped_or_count_as_centre() {
    let spec = lens(80.0, 40.0, 8.0);
    let cases = [
        ([7.0, -9.0], [1.0, -1.0]),
        ([f32::MAX, f32::MIN], [1.0, -1.0]),
        ([f32::NAN, 1.0], [0.0, 1.0]),
        ([1.0, f32::INFINITY], [1.0, 0.0]),
        ([f32::NEG_INFINITY, f32::NAN], [0.0, 0.0]),
    ];
    for (at, same_as) in cases {
        assert_eq!(
            bits(pressed(at).apply(spec)),
            bits(pressed(same_as).apply(spec)),
            "{at:?}"
        );
    }
}

#[test]
fn hostile_time_steps_change_nothing_or_stay_finite() {
    let spec = lens(80.0, 40.0, 8.0);
    let mut press = PressDeform::new();
    press.press([1.0, 1.0]);
    press.step(DT);
    let held = press.apply(spec);
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(press.step(dt), "still moving after dt {dt}");
        assert_eq!(bits(press.apply(spec)), bits(held), "dt {dt}");
    }
    press.step(f32::MAX);
    assert!(press.apply(spec).width.is_finite());
}

/// Deterministic pseudo-random numbers.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        u32::try_from(self.0 >> 32).unwrap()
    }

    fn pick(&mut self, from: &[f32]) -> f32 {
        from[self.next() as usize % from.len()]
    }

    /// Any finite bit pattern, or one of the edges.
    fn finite(&mut self) -> f32 {
        let v = f32::from_bits(self.next());
        if self.next() % 2 == 0 && v.is_finite() {
            v
        } else {
            self.pick(&[
                0.0,
                -0.0,
                1.0,
                -1.0,
                40.0,
                f32::MAX,
                f32::MIN,
                f32::MIN_POSITIVE,
            ])
        }
    }
}

#[test]
fn settled_shape_matches_the_formulas_for_many_lenses() {
    let sizes = [1.0, 7.5, 24.0, 40.0, 70.0, 71.0, 96.0, 640.0, 4096.0];
    let radii = [0.0, 4.0, 12.0, 20.0, 48.0, 9999.0];
    let points = [-1.0, -0.6, -0.01, 0.0, 0.3, 1.0];
    let mut cases = 0;
    for ax in points {
        for ay in points {
            let press = pressed([ax, ay]);
            for w in sizes {
                for h in sizes {
                    for r in radii {
                        let s = (0.17 * f64::from(w).min(f64::from(h))).min(12.0);
                        let (ax, ay, w64, h64, r64) = (
                            f64::from(ax),
                            f64::from(ay),
                            f64::from(w),
                            f64::from(h),
                            f64::from(r),
                        );
                        let (nw, nh) = (w64 + ax.abs() * s, h64 + ay.abs() * s);
                        let centre = (
                            100.0 + 0.5 * w64 + 0.5 * ax * s,
                            50.0 + 0.5 * h64 + 0.5 * ay * s,
                        );
                        let quarter = 0.25 * (nw - w64).min(nh - h64);
                        let radius = r64.max((r64 + quarter).min(0.5 * nw.min(nh)));
                        let got = press.apply(lens(w, h, r));
                        let want = [centre.0 - 0.5 * nw, centre.1 - 0.5 * nh, nw, nh, radius];
                        let got = [got.x, got.y, got.width, got.height, got.corner_radius];
                        for (g, want) in got.iter().zip(want) {
                            assert!(
                                (f64::from(*g) - want).abs() < 0.01,
                                "{w}x{h} r{r} at [{ax}, {ay}]: {got:?}"
                            );
                        }
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 6 * 6 * 9 * 9 * 6);
}

#[test]
fn random_gestures_stay_finite_bounded_and_come_to_rest() {
    let mut rng = Rng(7);
    let touches = [
        -9.0,
        -1.0,
        -0.5,
        0.0,
        0.001,
        0.5,
        1.0,
        9.0,
        f32::NAN,
        f32::INFINITY,
    ];
    let steps = [0.0, -1.0, f32::NAN, 1e-6, 0.004, DT, 0.033, 0.25, 9.0];
    let mut press = PressDeform::new();
    let mut checked = 0;
    for gesture in 0..2000 {
        match rng.next() % 4 {
            0 => press.release(),
            1 => press.press([rng.pick(&touches), rng.pick(&touches)]),
            _ => {
                press.step(rng.pick(&steps));
            }
        }
        for _ in 0..10 {
            let mut spec = lens(1.0, 1.0, 0.0);
            spec.x = rng.finite();
            spec.y = rng.finite();
            spec.width = rng.finite();
            spec.height = rng.finite();
            spec.corner_radius = rng.finite();
            let got = press.apply(spec);
            let label = format!("gesture {gesture}: {spec:?} -> {got:?}");
            assert!(
                bits(got).map(f32::from_bits).iter().all(|v| v.is_finite()),
                "{label}"
            );
            assert!(
                got.width >= spec.width && got.height >= spec.height,
                "{label}"
            );
            assert!(got.corner_radius >= spec.corner_radius, "{label}");
            assert_eq!(bits(got)[5..], bits(spec)[5..], "{label}");
            let small = lens(300.0, 200.0, 20.0);
            let moved = press.apply(small);
            assert!(moved.width <= 312.0 && moved.height <= 212.0, "{label}");
            assert!((moved.x - small.x).abs() <= 12.0, "{label}");
            assert!((moved.y - small.y).abs() <= 12.0, "{label}");
            checked += 1;
        }
        if gesture % 100 == 99 {
            press.release();
            settle(&mut press);
            for spec in odd_specs() {
                assert_eq!(bits(press.apply(spec)), bits(spec), "gesture {gesture}");
            }
        }
    }
    assert_eq!(checked, 20_000);
}

#[test]
fn odd_touch_points_behave_like_their_plain_form_while_moving() {
    let spec = lens(300.0, 200.0, 20.0);
    let cases = [
        ([7.0, -9.0], [1.0, -1.0]),
        ([f32::NAN, f32::INFINITY], [0.0, 0.0]),
        ([f32::NEG_INFINITY, -0.0], [0.0, 0.0]),
    ];
    for (at, same_as) in cases {
        for start in [[0.0, 0.0], [1.0, 1.0], [-0.5, 0.5]] {
            let (mut a, mut b) = (pressed(start), pressed(start));
            a.press(at);
            b.press(same_as);
            for frame in 0..40 {
                assert_eq!(a.step(DT), b.step(DT), "{at:?} from {start:?}");
                assert_eq!(
                    bits(a.apply(spec)),
                    bits(b.apply(spec)),
                    "{at:?} from {start:?}, frame {frame}"
                );
            }
        }
    }
}

#[test]
fn pressing_again_during_a_release_uses_the_press_spring() {
    let spec = lens(300.0, 200.0, 20.0);
    let mut press = pressed([1.0, 0.0]);
    press.release();
    press.release();
    settle(&mut press);
    press.press([1.0, 0.0]);
    press.step(0.05);
    let grown = press.apply(spec).width - spec.width;
    let want = 12.0 * (1.0 - 2.4 * (-1.4_f32).exp());
    assert!((grown - want).abs() < 1e-3, "{grown} != {want}");
}
