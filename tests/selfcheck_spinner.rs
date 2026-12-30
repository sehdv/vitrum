use std::f64::consts::TAU;

use vitrum::LensSpec;
use vitrum::components::{GlassSpinner, UiRect};

const PERIOD: f64 = 1.1;
const DT: f32 = 1.0 / 60.0;

fn bounds() -> UiRect {
    UiRect::new(10.0, 20.0, 80.0, 80.0)
}

fn running(b: UiRect) -> GlassSpinner {
    let mut s = GlassSpinner::new(b);
    s.set_active(true);
    s
}

fn center(l: &LensSpec) -> [f64; 2] {
    [
        f64::from(l.x) + 0.5 * f64::from(l.width),
        f64::from(l.y) + 0.5 * f64::from(l.height),
    ]
}

/// Expected drop centres after `time` seconds of motion.
fn model(b: UiRect, time: f64) -> [[f64; 2]; 3] {
    let side = f64::from(b.width.min(b.height));
    let radius = (side - side / 4.0) / 2.0;
    let [cx, cy] = b.center().map(f64::from);
    let phase = (time / PERIOD).fract();
    let gap = 0.725 - 0.275 * (TAU * phase).cos();
    [0.0, 1.0, 2.0].map(|i| {
        let a = TAU * (phase + (1.0 - i) * gap / 3.0);
        [cx + radius * a.cos(), cy + radius * a.sin()]
    })
}

fn assert_at(s: &GlassSpinner, b: UiRect, time: f64, tol: f64) {
    for (lens, want) in s.lenses().iter().zip(model(b, time)) {
        let got = center(lens);
        assert!(
            (got[0] - want[0]).abs() < tol && (got[1] - want[1]).abs() < tol,
            "t={time}: {got:?} != {want:?}"
        );
    }
}

#[test]
fn starts_inactive_and_hidden() {
    let mut s = GlassSpinner::new(bounds());
    let before = s.lenses();
    assert_eq!(s.opacity(), 0.0);
    assert!(before.iter().all(|l| l.opacity == 0.0));
    assert!(!s.step(DT));
    assert_eq!(s.lenses(), before);
}

#[test]
fn drops_follow_the_model_at_any_frame_rate() {
    for dt in [1.0 / 240.0, DT, 1.0 / 30.0, 0.2, 0.7, 3.4] {
        let mut s = running(bounds());
        assert_at(&s, bounds(), 0.0, 1e-3);
        for n in 1..=200 {
            assert!(s.step(dt));
            assert_at(&s, bounds(), f64::from(n) * f64::from(dt), 1e-3);
        }
    }
}

#[test]
fn gaps_breathe_drops_move_forward_and_the_turn_repeats() {
    let mut s = running(bounds());
    let [cx, cy] = bounds().center().map(f64::from);
    let turns = |s: &GlassSpinner| {
        s.lenses().map(|l| {
            let [x, y] = center(&l);
            (y - cy).atan2(x - cx) / TAU
        })
    };
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    let mut last = turns(&s);
    let first = s.lenses();
    for _ in 0..1100 {
        s.step(0.001);
        let now = turns(&s);
        for i in 0..3 {
            let moved = (now[i] - last[i]).rem_euclid(1.0);
            assert!(moved > 0.0 && moved < 0.01, "drop {i} moved {moved}");
        }
        for i in 0..2 {
            let gap = (now[i] - now[i + 1]).rem_euclid(1.0) * 3.0;
            low = low.min(gap);
            high = high.max(gap);
        }
        last = now;
    }
    assert!((low - 0.45).abs() < 1e-3, "smallest gap {low}");
    assert!((high - 1.0).abs() < 1e-3, "largest gap {high}");
    for (a, b) in s.lenses().iter().zip(first) {
        assert!((a.x - b.x).abs() < 1e-2 && (a.y - b.y).abs() < 1e-2);
    }
}

#[test]
fn no_drop_leaves_bounds() {
    for (x, y, w, h) in [
        (0.0, 0.0, 80.0, 80.0),
        (10.0, 20.0, 200.0, 40.0),
        (-50.0, -7.0, 24.0, 300.0),
        (5.0, 5.0, 3.0, 3.0),
        (5.0, 5.0, 0.5, 9.0),
        (5.0, 5.0, 0.0, 0.0),
    ] {
        let mut s = running(UiRect::new(x, y, w, h));
        let d = w.min(h) / 4.0;
        for _ in 0..120 {
            s.step(0.01);
            for l in s.lenses() {
                assert_eq!((l.width, l.height, l.corner_radius), (d, d, d / 2.0));
                assert!(l.x >= x - 1e-4 && l.x + l.width <= x + w + 1e-4, "{l:?}");
                assert!(l.y >= y - 1e-4 && l.y + l.height <= y + h + 1e-4, "{l:?}");
            }
        }
    }
}

#[test]
fn fades_out_within_300_ms() {
    for hz in [30_u16, 60, 144, 1000] {
        let mut s = running(bounds());
        let dt = 1.0 / f32::from(hz);
        for _ in 0..hz {
            assert!(s.step(dt));
        }
        assert_eq!(s.opacity(), 1.0);
        s.set_active(false);
        let mut time = 0.0;
        let mut last = s.opacity();
        while s.step(dt) {
            assert!(s.opacity() <= last && s.opacity() >= 0.0);
            assert!(s.lenses().iter().all(|l| l.opacity == s.opacity()));
            last = s.opacity();
            time += dt;
            assert!(time < 0.3 + dt, "{hz} Hz: still visible after {time}");
        }
        assert_eq!(s.opacity(), 0.0);
        assert!(s.lenses().iter().all(|l| l.opacity == 0.0));
    }
}

#[test]
fn bad_dt_changes_nothing() {
    for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -0.0, 0.0] {
        for active in [true, false] {
            let mut s = running(bounds());
            s.step(0.05);
            s.set_active(active);
            let (lenses, opacity) = (s.lenses(), s.opacity());
            assert!(s.step(dt), "still active or fading");
            assert_eq!((s.lenses(), s.opacity()), (lenses, opacity), "dt {dt}");
        }
        assert!(!GlassSpinner::new(bounds()).step(dt));
    }
    let mut s = running(bounds());
    s.step(f32::MAX);
    s.step(f32::MAX);
    assert!(
        s.lenses()
            .iter()
            .all(|l| l.x.is_finite() && l.y.is_finite())
    );
}

#[test]
fn angle_is_exact_after_an_hour() {
    let mut s = running(bounds());
    for _ in 0..216_000 {
        s.step(DT);
    }
    assert_at(&s, bounds(), 216_000.0 * f64::from(DT), 1e-3);
}

#[test]
fn reactivated_spinner_starts_where_it_stopped() {
    let mut s = running(bounds());
    for _ in 0..40 {
        s.step(DT);
    }
    s.set_active(false);
    while s.step(DT) {}
    let stopped = s.lenses();
    for _ in 0..500 {
        assert!(!s.step(DT));
    }
    assert_eq!(s.lenses(), stopped);
    s.set_active(true);
    assert_eq!(s.lenses(), stopped);
    assert!(s.step(DT));
    assert!(s.opacity() > 0.0 && s.opacity() < 0.5);
    for (a, b) in s.lenses().iter().zip(stopped) {
        assert!((a.x - b.x).abs() < 8.0 && (a.y - b.y).abs() < 8.0);
    }
}

/// Uneven frame times, in seconds, from a fixed pseudo random sequence.
fn jitter(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    [1e-6, 5e-6, 1e-4, 0.004, 1.0 / 144.0, DT, 0.033, 0.12][(*seed >> 16) as usize % 8]
}

#[test]
fn hidden_means_exactly_zero_after_any_toggle_history() {
    let mut cases = 0;
    for first in [1e-7, 1e-6, 5e-6, 1e-5, 1e-3, DT, 0.05, 0.2, 1.0] {
        for second in [1e-7, 5e-6, DT, 1.0] {
            let mut s = running(bounds());
            s.step(first);
            s.set_active(false);
            let mut frames = 0;
            while s.step(second) {
                frames += 1;
                if second >= DT {
                    assert!(frames < 100, "{first} {second}");
                } else if frames > 100 {
                    while s.step(DT) {}
                    break;
                }
            }
            assert_eq!(
                s.opacity(),
                0.0,
                "shown for {first}, then steps of {second}"
            );
            assert!(s.lenses().iter().all(|l| l.opacity == 0.0));
            cases += 1;
        }
    }
    assert_eq!(cases, 36);
}

#[test]
fn random_toggles_keep_every_promise() {
    let mut seed = 7;
    let mut s = GlassSpinner::new(bounds());
    let mut time = 0.0_f64;
    let mut hidden_checks = 0;
    for round in 0..400 {
        let active = round % 2 == 0;
        let before = (s.lenses(), s.opacity());
        s.set_active(active);
        s.set_active(active);
        if active {
            assert_eq!((s.lenses(), s.opacity()), before, "no jump on activation");
        }
        let mut off_for = 0.0;
        for _ in 0..(seed >> 24) % 40 + 1 {
            let dt = jitter(&mut seed);
            let visible = s.opacity() > 0.0;
            let still = s.step(dt);
            assert!((0.0..=1.0).contains(&s.opacity()));
            if active {
                assert!(still);
            } else {
                off_for += dt;
            }
            // The frame that hides the drops still moves them.
            if still || visible {
                time += f64::from(dt);
            }
            if !still {
                assert_eq!(s.opacity(), 0.0, "round {round}");
                hidden_checks += 1;
            }
            assert!(!still || active || off_for < 0.3 + 0.12, "round {round}");
        }
        assert_at(&s, bounds(), time, 1e-3);
    }
    assert!(hidden_checks > 100, "{hidden_checks}");
}

#[test]
fn any_bounds_give_usable_lenses() {
    let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -40.0, 0.0, 40.0];
    let mut cases = 0;
    for x in odd {
        for width in odd {
            for height in odd {
                // A literal skips the checks of `UiRect::new`.
                let mut s = running(UiRect {
                    x,
                    y: x,
                    width,
                    height,
                });
                s.step(0.3);
                for l in s.lenses() {
                    for v in [l.x, l.y, l.width, l.height, l.corner_radius] {
                        assert!(v.is_finite(), "{x} {width} {height}: {l:?}");
                    }
                    assert!(
                        l.width >= 0.0 && l.height >= 0.0,
                        "{x} {width} {height}: {l:?}"
                    );
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 216);
    for (x, side) in [(-20_000.0_f32, 16.0_f32), (20_000.0, 16.0), (0.0, 8000.0)] {
        let mut s = running(UiRect::new(x, x, side, side * 2.0));
        let slack = 4.0 * f32::EPSILON * (x.abs() + 2.0 * side);
        for _ in 0..1100 {
            s.step(0.001);
            for l in s.lenses() {
                assert!(l.x >= x - slack && l.x + l.width <= x + side + slack);
                assert!(l.y >= x - slack && l.y + l.height <= x + 2.0 * side + slack);
            }
        }
    }
}

#[test]
fn reactivation_near_the_end_of_a_fade_still_hides_completely() {
    let mut nearly_hidden = 0;
    for frames in 150..320 {
        for tiny in [1e-7, 1e-6, 1e-5, 2e-5, 3e-5] {
            let mut s = running(bounds());
            s.step(1.0);
            s.set_active(false);
            for _ in 0..frames {
                s.step(0.001);
            }
            nearly_hidden += u32::from(s.opacity() > 0.0 && s.opacity() < 0.002);
            s.set_active(true);
            s.step(tiny);
            s.set_active(false);
            if !s.step(DT) {
                assert_eq!(s.opacity(), 0.0, "{frames} frames, then {tiny}");
            }
        }
    }
    assert!(nearly_hidden > 100, "{nearly_hidden}");
}
