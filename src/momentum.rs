//! Pointer velocity, momentum like touch scrolling and rubber-band resistance.

use crate::components::finite_or;

const MAX_VELOCITY: f32 = 20_000.0;
const STOP_SPEED: f64 = 5.0;
const WINDOW_SECS: f32 = 0.08;
// shortcut: above about 390 pushes a second, 32 samples cover less than 80 ms; enlarge if a
// caller ever pushes once per pointer event.
const SAMPLES: usize = 32;

/// Pointer velocity along one axis, measured over the last 80 ms.
#[derive(Debug, Clone, Default)]
pub struct VelocityTracker {
    /// Seconds since the sample before, and the position; newest first.
    samples: [(f32, f32); SAMPLES],
    len: usize,
}

impl VelocityTracker {
    /// Forgets all samples and starts again at `position`.
    pub fn reset(&mut self, position: f32) {
        self.len = 0;
        if position.is_finite() {
            self.samples[0] = (0.0, position);
            self.len = 1;
        }
    }

    /// Records the position `dt_secs` after the previous sample.
    pub fn push(&mut self, dt_secs: f32, position: f32) {
        if dt_secs.is_finite() && dt_secs > 0.0 && position.is_finite() {
            self.samples.rotate_right(1);
            self.samples[0] = (dt_secs, position);
            self.len = SAMPLES.min(self.len + 1);
        }
    }

    /// Velocity in px per second.
    #[must_use]
    pub fn velocity(&self) -> f32 {
        let (mut age, mut span, mut first) = (0.0, 0.0, 0.0);
        for pair in self.samples[..self.len].windows(2) {
            age += pair[0].0;
            // The margin keeps a sample that rounding puts just past the window.
            if age > WINDOW_SECS + 1e-6 {
                break;
            }
            (span, first) = (age, pair[1].1);
        }
        if span > 0.0 {
            ((self.samples[0].1 - first) / span).clamp(-MAX_VELOCITY, MAX_VELOCITY)
        } else {
            0.0
        }
    }
}

/// How fast momentum slows down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Deceleration {
    /// Keeps 0.998 of the speed each millisecond.
    #[default]
    Normal,
    /// Keeps 0.99 of the speed each millisecond.
    Fast,
}

/// Movement along one axis after release, computed in closed form from the elapsed time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Momentum {
    start: f32,
    launch: f32,
    /// Natural logarithm of the speed kept per second (negative).
    decay: f64,
    elapsed: f64,
    /// Time at which the speed has fallen to `STOP_SPEED`.
    stop: f64,
}

impl Momentum {
    /// Momentum from `position` in px with `velocity` in px per second.
    #[must_use]
    pub fn new(position: f32, velocity: f32, rate: Deceleration) -> Self {
        let launch = finite_or(velocity, 0.0).clamp(-MAX_VELOCITY, MAX_VELOCITY);
        let per_ms: f64 = match rate {
            Deceleration::Normal => 0.998,
            Deceleration::Fast => 0.99,
        };
        let decay = 1000.0 * per_ms.ln();
        Self {
            start: finite_or(position, 0.0),
            launch,
            decay,
            elapsed: 0.0,
            stop: (STOP_SPEED / f64::from(launch.abs()).max(STOP_SPEED)).ln() / decay,
        }
    }

    /// Advances by `dt_secs` seconds. Returns `true` while still moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if dt_secs.is_finite() && dt_secs > 0.0 {
            self.elapsed += f64::from(dt_secs);
        }
        self.is_moving()
    }

    /// Current position in px.
    #[must_use]
    pub fn position(&self) -> f32 {
        self.position_at(self.elapsed.min(self.stop))
    }

    /// Current velocity in px per second.
    #[must_use]
    pub fn velocity(&self) -> f32 {
        if self.is_moving() {
            (f64::from(self.launch) * (self.decay * self.elapsed).exp()) as f32
        } else {
            0.0
        }
    }

    /// Where the movement comes to rest.
    #[must_use]
    pub fn rest_position(&self) -> f32 {
        self.position_at(self.stop)
    }

    /// Seconds from now until `position` is reached; `None` when it never is.
    pub(crate) fn time_to(&self, position: f32) -> Option<f32> {
        let distance = f64::from(position) - f64::from(self.start);
        let secs = (distance * self.decay / f64::from(self.launch)).ln_1p() / self.decay;
        (self.elapsed..=self.stop)
            .contains(&secs)
            .then_some((secs - self.elapsed) as f32)
    }

    fn is_moving(&self) -> bool {
        self.elapsed < self.stop
    }

    fn position_at(&self, secs: f64) -> f32 {
        let distance = f64::from(self.launch) * (self.decay * secs).exp_m1() / self.decay;
        (f64::from(self.start) + distance) as f32
    }
}

/// Resisted distance for a drag of `overshoot` px past a limit; never more than `viewport`.
#[must_use]
pub fn rubber_band(overshoot: f32, viewport: f32) -> f32 {
    if !(overshoot.is_finite() && viewport.is_finite() && viewport > 0.0) {
        return 0.0;
    }
    let d = f64::from(viewport);
    let x = 0.55 * f64::from(overshoot.abs()) / d;
    ((d * x / (x + 1.0)) as f32).copysign(overshoot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Deceleration::{Fast, Normal};

    fn track(samples: &[(f32, f32)]) -> VelocityTracker {
        let mut t = VelocityTracker::default();
        t.reset(0.0);
        for &(dt, p) in samples {
            t.push(dt, p);
        }
        t
    }

    /// Frames of `1 / fps` seconds, `n` of them at `speed`, going on from `from`.
    fn run(t: &mut VelocityTracker, fps: f32, n: u16, from: f32, speed: f32) -> f32 {
        for i in 1..=n {
            t.push(1.0 / fps, from + speed * f32::from(i) / fps);
        }
        from + speed * f32::from(n) / fps
    }

    fn near(a: f32, b: f32, tol: f32) {
        assert!((a - b).abs() <= tol, "{a} != {b}");
    }

    #[test]
    fn velocity_is_the_slope_over_the_last_80_ms() {
        for fps in [30.0, 60.0, 240.0, 1000.0] {
            for speed in [-3000.0, -40.0, 250.0, 9000.0] {
                let mut t = track(&[]);
                let p = run(&mut t, fps, 100, 0.0, speed);
                near(t.velocity(), speed, speed.abs() * 1e-3);
                // Older movement, or what no longer fits, must not count.
                run(&mut t, fps, 100, p, -speed / 2.0);
                near(t.velocity(), -speed / 2.0, speed.abs() * 1e-3);
            }
        }
        // 20 ms frames: exactly four intervals lie inside the window, with the speed
        // changing inside it and a jump just before it.
        let t = track(&[
            (0.02, 1000.0),
            (0.02, 1000.0),
            (0.02, 1030.0),
            (0.02, 1040.0),
            (0.02, 1050.0),
            (0.02, 1060.0),
        ]);
        near(t.velocity(), 750.0, 0.1);
    }

    #[test]
    fn velocity_is_zero_without_recent_movement() {
        assert_eq!(VelocityTracker::default().velocity(), 0.0);
        assert_eq!(track(&[]).velocity(), 0.0);
        let mut t = VelocityTracker::default();
        t.push(0.01, 50.0);
        assert_eq!(t.velocity(), 0.0);
        for fps in [30.0, 60.0, 240.0, 1000.0] {
            let mut t = track(&[]);
            let p = run(&mut t, fps, 40, 0.0, 1000.0);
            let mut gap = t.clone();
            gap.push(0.1, p);
            assert_eq!(gap.velocity(), 0.0);
            for _ in 0..(fps * 0.1).ceil() as u16 {
                t.push(1.0 / fps, p);
            }
            assert_eq!(t.velocity(), 0.0, "{fps}");
            t.reset(p);
            assert_eq!(t.velocity(), 0.0);
        }
    }

    #[test]
    fn tracker_drops_bad_samples_and_bounds_the_speed() {
        let good = track(&[(0.01, 10.0)]);
        for (dt, p) in [
            (0.0, 99.0),
            (-1.0, 99.0),
            (f32::NAN, 99.0),
            (f32::INFINITY, 99.0),
            (0.01, f32::NAN),
            (0.01, f32::INFINITY),
        ] {
            let mut t = good.clone();
            t.push(dt, p);
            assert_eq!(t.velocity(), good.velocity(), "{dt} {p}");
        }
        for p in [f32::MAX, 1e9] {
            assert_eq!(track(&[(0.01, p)]).velocity(), MAX_VELOCITY);
            assert_eq!(track(&[(f32::MIN_POSITIVE, -p)]).velocity(), -MAX_VELOCITY);
        }
        let mut t = good.clone();
        t.reset(f32::NAN);
        t.push(0.01, 500.0);
        assert_eq!(t.velocity(), 0.0);
    }

    /// Position and speed of the design's closed forms, `ms` after the launch.
    fn closed_form(v0: f64, r: f64, ms: f64) -> (f64, f64) {
        let factor = r.powf(ms);
        (v0 / 1000.0 * (factor - 1.0) / r.ln(), v0 * factor)
    }

    #[test]
    fn momentum_follows_the_closed_forms() {
        assert_eq!(Deceleration::default(), Normal);
        for (rate, r) in [(Normal, 0.998), (Fast, 0.99)] {
            for v0 in [-20_000.0, -300.0, 6.0, 1200.0] {
                let mut m = Momentum::new(40.0, v0, rate);
                let stop_ms = (5.0 / f64::from(v0.abs())).ln() / f64::ln(r);
                let (rest, _) = closed_form(f64::from(v0), r, stop_ms);
                near(m.rest_position(), 40.0 + rest as f32, 0.01);
                let mut ms = 0.0;
                while m.step(0.008) {
                    ms += 8.0;
                    let (p, v) = closed_form(f64::from(v0), r, ms);
                    near(m.position(), 40.0 + p as f32, 0.01);
                    near(m.velocity(), v as f32, v0.abs() * 1e-5);
                }
                near(ms as f32, stop_ms as f32, 8.01);
                assert_eq!(m.position().to_bits(), m.rest_position().to_bits());
                assert_eq!(m.velocity(), 0.0);
                let done = m;
                assert!(!m.step(1.0));
                assert_eq!(m.position(), done.position());
            }
        }
        let rest = |rate| Momentum::new(0.0, 1000.0, rate).rest_position();
        assert!(rest(Normal) > rest(Fast));
    }

    #[test]
    fn momentum_does_not_depend_on_the_frame_rate() {
        for v0 in [-8000.0, 90.0, 20_000.0] {
            for rate in [Normal, Fast] {
                for total in [0.05, 0.7, 20.0] {
                    let mut one = Momentum::new(0.0, v0, rate);
                    one.step(total);
                    for steps in [[1.0 / 30.0; 2], [1.0 / 240.0; 2], [0.001, 0.047]] {
                        let (mut m, mut left, mut i) = (Momentum::new(0.0, v0, rate), total, 0);
                        while left > 0.0 {
                            let dt = f32::min(steps[i % 2], left);
                            m.step(dt);
                            left -= dt;
                            i += 1;
                        }
                        near(m.position(), one.position(), 0.5);
                    }
                }
            }
        }
    }

    #[test]
    fn time_to_counts_from_now_and_only_reaches_what_lies_ahead() {
        for (start, v0, rate) in [
            (0.0, 1200.0, Normal),
            (40.0, -300.0, Normal),
            (-250.0, 20_000.0, Fast),
            (7.0, -90.0, Fast),
        ] {
            let mut m = Momentum::new(start, v0, rate);
            let ahead = f32::copysign(1.0, v0);
            assert_eq!(m.time_to(start), Some(0.0), "{v0}");
            for never in [
                start - ahead,
                m.rest_position() + ahead,
                m.rest_position() + ahead * 1e7,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                assert_eq!(m.time_to(never), None, "{v0} {never}");
            }
            for elapsed in [0.0, 0.25, 0.5] {
                let now = f64::from(elapsed) * m.stop;
                m.step((now - m.elapsed) as f32);
                for part in [0.6, 0.75, 0.95] {
                    let at = part * m.stop;
                    let secs = m.time_to(m.position_at(at));
                    let wanted = (at - m.elapsed) as f32;
                    assert!(
                        secs.is_some_and(|s| (s - wanted).abs() <= 1e-3),
                        "{v0} {elapsed} {part}: {secs:?} != {wanted}"
                    );
                }
            }
            // Passed already.
            assert_eq!(m.time_to(start), None, "{v0}");
        }
    }

    #[test]
    fn a_slow_launch_rests_where_it_started() {
        for v0 in [0.0, 4.9, -5.0] {
            let mut m = Momentum::new(7.0, v0, Normal);
            assert_eq!(m.rest_position(), 7.0);
            assert!(!m.step(0.01));
            assert_eq!(m.position(), 7.0);
        }
    }

    #[test]
    fn momentum_stays_finite_and_ignores_bad_input() {
        let odd = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MAX,
            f32::MIN,
            f32::MIN_POSITIVE,
            0.0,
            -1.0,
        ];
        for p in odd {
            for v in odd {
                for dt in odd {
                    let mut m = Momentum::new(p, v, Normal);
                    let before = m;
                    m.step(dt);
                    if !(dt.is_finite() && dt > 0.0) {
                        assert_eq!(m, before);
                    }
                    for out in [m.position(), m.velocity(), m.rest_position()] {
                        assert!(out.is_finite(), "{p} {v} {dt}");
                    }
                    assert!(m.velocity().abs() <= MAX_VELOCITY);
                }
            }
        }
        assert_eq!(
            Momentum::new(0.0, 1e9, Fast),
            Momentum::new(0.0, MAX_VELOCITY, Fast)
        );
    }

    #[test]
    fn rubber_band_resists_and_never_passes_the_viewport() {
        for d in [1.0, 400.0, 3000.0] {
            near(rubber_band(d / 0.55, d), d / 2.0, d * 1e-5);
            near(rubber_band(d * 1e-6, d) / (d * 1e-6), 0.55, 1e-4);
            let mut last = 0.0;
            for x in [d * 0.01, d, d * 10.0, 1e12, f32::MAX] {
                let b = rubber_band(x, d);
                assert!(b >= last && b <= d, "{x} {d} {b}");
                assert_eq!(rubber_band(-x, d), -b);
                last = b;
            }
        }
        assert_eq!(rubber_band(f32::MAX, f32::MIN_POSITIVE), f32::MIN_POSITIVE);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(rubber_band(bad, 100.0), 0.0);
            assert_eq!(rubber_band(10.0, bad), 0.0);
        }
        for d in [0.0, -1.0] {
            assert_eq!(rubber_band(10.0, d), 0.0);
        }
    }
}
