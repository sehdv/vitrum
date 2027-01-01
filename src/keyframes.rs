//! Keyframe tracks and stagger delays for sequenced animations.

use crate::components::finite_or;
use crate::easing::Easing;

/// One value of a [`Keyframes`] track at a point in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub at_secs: f32,
    pub value: f32,
    /// Curve of the segment that leads into this keyframe.
    pub easing: Easing,
}

/// A track of values over time, advanced with [`Keyframes::step`].
#[derive(Debug, Clone, PartialEq)]
pub struct Keyframes {
    frames: Vec<Keyframe>,
    // f64 so that many small steps do not drift.
    elapsed: f64,
    repeat: bool,
}

impl Keyframes {
    /// Sorts `frames` by time. Non-finite times and values are dropped, negative times become 0.
    #[must_use]
    pub fn new(frames: &[Keyframe]) -> Self {
        let mut frames: Vec<Keyframe> = frames
            .iter()
            .filter(|f| f.at_secs.is_finite() && f.value.is_finite())
            .map(|&f| Keyframe {
                at_secs: if f.at_secs > 0.0 { f.at_secs } else { 0.0 },
                ..f
            })
            .collect();
        frames.sort_by(|a, b| a.at_secs.total_cmp(&b.at_secs));
        Self {
            frames,
            elapsed: 0.0,
            repeat: false,
        }
    }

    /// Makes the track start over after its last keyframe.
    #[must_use]
    pub fn looping(mut self, repeat: bool) -> Self {
        self.repeat = repeat;
        self
    }

    /// Advances the track by `dt_secs`. Returns `true` while still running.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let duration = f64::from(self.duration_secs());
        if dt_secs.is_finite() && dt_secs > 0.0 && duration > 0.0 {
            let dt = f64::from(dt_secs);
            self.elapsed = if self.repeat {
                // Wrap dt first: a huge one would swallow the elapsed time.
                (self.elapsed + dt % duration) % duration
            } else {
                (self.elapsed + dt).min(duration)
            };
        }
        !self.is_done()
    }

    /// Returns the value at the current time, 0 for a track without keyframes.
    #[must_use]
    pub fn value(&self) -> f32 {
        // With no duration every keyframe is at time 0 and the last one holds.
        let next = self
            .frames
            .partition_point(|f| f64::from(f.at_secs) <= self.elapsed);
        let Some(from) = self.frames[..next].last() else {
            return self.frames.first().map_or(0.0, |f| f.value);
        };
        let Some(to) = self.frames.get(next) else {
            return from.value;
        };
        let start = f64::from(from.at_secs);
        let t = (self.elapsed - start) / (f64::from(to.at_secs) - start);
        let e = to.easing.eval(t as f32);
        // In f64 so that rounding cannot leave the range of the two values.
        let e = f64::from(e);
        (f64::from(from.value) * (1.0 - e) + f64::from(to.value) * e) as f32
    }

    /// Returns the time of the last keyframe.
    #[must_use]
    pub fn duration_secs(&self) -> f32 {
        self.frames.last().map_or(0.0, |f| f.at_secs)
    }

    /// Returns `true` once a track that does not loop, or has no duration, is at its end.
    #[must_use]
    pub fn is_done(&self) -> bool {
        let duration = f64::from(self.duration_secs());
        duration == 0.0 || (!self.repeat && self.elapsed >= duration)
    }

    /// Goes back to time 0.
    pub fn restart(&mut self) {
        self.elapsed = 0.0;
    }
}

/// Which element of a staggered group starts first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaggerFrom {
    First,
    Last,
    Center,
}

/// Start delay in seconds of element `index` in a group of `count`.
#[must_use]
pub fn stagger_delay(index: usize, count: usize, step_secs: f32, from: StaggerFrom) -> f32 {
    let Some(last) = count.checked_sub(1) else {
        return 0.0;
    };
    let index = index.min(last);
    let places = match from {
        StaggerFrom::First => index,
        StaggerFrom::Last => last - index,
        // Distance to the middle element, or to the nearer of the two middle ones.
        StaggerFrom::Center => (last / 2).saturating_sub(index) + index.saturating_sub(count / 2),
    };
    (places as f32 * finite_or(step_secs, 0.0).max(0.0)).min(f32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVES: [Easing; 5] = [
        Easing::Linear,
        Easing::EaseOutCubic,
        Easing::EaseInOutCubic,
        Easing::EaseOutExpo,
        Easing::EaseOutQuint,
    ];

    fn frame(at_secs: f32, value: f32, easing: Easing) -> Keyframe {
        Keyframe {
            at_secs,
            value,
            easing,
        }
    }

    fn track(points: &[(f32, f32)]) -> Keyframes {
        let frames: Vec<_> = points
            .iter()
            .map(|&(at, v)| frame(at, v, Easing::Linear))
            .collect();
        Keyframes::new(&frames)
    }

    fn at(track: &Keyframes, secs: f32) -> f32 {
        let mut t = track.clone();
        t.step(secs);
        t.value()
    }

    #[test]
    fn frames_are_hit_exactly_and_each_segment_uses_the_later_easing() {
        for curve in CURVES {
            let points = [(0.1, 0.3), (0.7, -9.7), (1.3, f32::MAX), (2.9, f32::MIN)];
            let t = Keyframes::new(&points.map(|(a, v)| frame(a, v, curve)));
            for (secs, value) in points {
                assert_eq!(at(&t, secs), value, "{curve:?} at {secs}");
            }
            assert_eq!(at(&t, 0.05), 0.3);
            assert_eq!(at(&t, 99.0), f32::MIN);
            assert!(at(&t, 2.0).is_finite());

            let two = Keyframes::new(&[frame(1.0, 10.0, Easing::Linear), frame(3.0, 30.0, curve)]);
            for secs in [1.25, 2.0, 2.75] {
                let want = 10.0 + 20.0 * curve.eval((secs - 1.0) / 2.0);
                assert!((at(&two, secs) - want).abs() < 1e-4, "{curve:?} at {secs}");
            }
        }
    }

    #[test]
    fn input_is_sorted_cleaned_and_duplicates_jump() {
        let nan = f32::NAN;
        let inf = f32::INFINITY;
        // (frames, duration, values read at times)
        type Case<'a> = (&'a [(f32, f32)], f32, &'a [(f32, f32)]);
        let cases: [Case; 7] = [
            (&[], 0.0, &[(0.0, 0.0), (1.0, 0.0)]),
            (
                &[(2.0, 20.0), (1.0, 10.0)],
                2.0,
                &[(0.5, 10.0), (1.5, 15.0)],
            ),
            (
                &[(nan, 1.0), (inf, 2.0), (1.0, nan), (1.0, -inf), (2.0, 7.0)],
                2.0,
                &[(0.0, 7.0), (1.0, 7.0)],
            ),
            (
                &[(-1.0, 4.0), (-2.0, 6.0), (2.0, 8.0)],
                2.0,
                &[(0.0, 6.0), (1.0, 7.0)],
            ),
            (
                &[
                    (0.0, 0.0),
                    (1.0, 10.0),
                    (1.0, 20.0),
                    (1.0, 30.0),
                    (2.0, 40.0),
                ],
                2.0,
                &[(0.5, 5.0), (1.0, 30.0), (1.5, 35.0)],
            ),
            (
                &[(1.0, 3.0), (1.0, 5.0), (2.0, 7.0)],
                2.0,
                &[(0.5, 3.0), (1.0, 5.0)],
            ),
            (&[(0.0, 1.0), (-3.0, 2.0)], 0.0, &[(0.0, 2.0), (1.0, 2.0)]),
        ];
        for (points, duration, reads) in cases {
            let t = track(points);
            assert_eq!(t.duration_secs(), duration, "{points:?}");
            for &(secs, value) in reads {
                assert_eq!(at(&t, secs), value, "{points:?} at {secs}");
            }
            for repeat in [false, true] {
                let t = t.clone().looping(repeat);
                assert_eq!(t.is_done(), duration == 0.0, "{points:?}");
            }
        }
    }

    #[test]
    fn step_reports_running_and_ignores_bad_dt() {
        let mut t = track(&[(0.0, 0.0), (1.0, 8.0)]);
        assert!(t.step(0.25));
        for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(t.step(dt));
            assert_eq!(t.value(), 2.0, "dt {dt}");
        }
        assert!(!t.step(5.0));
        assert!(t.is_done() && !t.step(f32::NAN));
        assert_eq!(t.value(), 8.0);
        t.restart();
        assert!(!t.is_done());
        assert_eq!(t.value(), 0.0);
    }

    #[test]
    fn looping_wraps_without_finishing() {
        let plain = track(&[(0.5, 2.0), (1.0, 4.0), (2.0, 8.0)]);
        let looped = plain.clone().looping(true);
        for dt in [0.25, 1.5, 2.0, 2.75, 4.0, 1001.5, 1e9, f32::MAX] {
            let mut t = looped.clone();
            assert!(t.step(dt));
            let phase = (f64::from(dt) % 2.0) as f32;
            assert_eq!(t.value(), at(&plain, phase), "dt {dt}");
        }
    }

    #[test]
    fn frame_rate_does_not_change_the_result() {
        for repeat in [false, true] {
            let ends = [30, 240].map(|fps| {
                let mut t = track(&[(0.0, 0.0), (0.7, 100.0)]).looping(repeat);
                for _ in 0..fps * 2 {
                    t.step(1.0 / fps as f32);
                }
                t.value()
            });
            assert!((ends[0] - ends[1]).abs() < 1e-2, "{ends:?}");
        }
    }

    #[test]
    fn stagger_delays_per_origin() {
        use StaggerFrom::{Center, First, Last};
        let cases: [(usize, StaggerFrom, &[f32]); 8] = [
            (1, Center, &[0.0, 0.0]),
            (2, Center, &[0.0, 0.0, 0.0]),
            (4, First, &[0.0, 0.5, 1.0, 1.5, 1.5]),
            (4, Last, &[1.5, 1.0, 0.5, 0.0, 0.0]),
            (4, Center, &[0.5, 0.0, 0.0, 0.5, 0.5]),
            (5, Center, &[1.0, 0.5, 0.0, 0.5, 1.0, 1.0]),
            (6, Center, &[1.0, 0.5, 0.0, 0.0, 0.5, 1.0]),
            (0, Last, &[0.0, 0.0]),
        ];
        for (count, from, want) in cases {
            for (index, &delay) in want.iter().enumerate() {
                let got = stagger_delay(index, count, 0.5, from);
                assert_eq!(got, delay, "{index} of {count} {from:?}");
            }
        }
        for from in [First, Last, Center] {
            for step in [0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(stagger_delay(0, 4, step, from), 0.0, "{from:?} {step}");
                assert_eq!(stagger_delay(3, 4, step, from), 0.0, "{from:?} {step}");
            }
            for index in [0, 2, usize::MAX] {
                let got = stagger_delay(index, usize::MAX, f32::MAX, from);
                assert!(got.is_finite() && got >= 0.0, "{from:?} {index}");
            }
        }
    }
}
