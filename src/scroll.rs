//! One scrolling axis: dragging, wheel, momentum and bounce.

use std::f32::consts::E;

use crate::components::finite_or;
use crate::momentum::{Deceleration, Momentum, VelocityTracker, rubber_band};
use crate::spring::Spring1D;

const BOUNCE_OMEGA: f32 = 14.0;
const GLIDE_OMEGA: f32 = 24.0;
/// Largest size or pointer position; keeps the spring arithmetic finite.
const MAX_SIZE: f32 = 1e9;

#[derive(Debug, Clone, Copy)]
enum Motion {
    Rest,
    /// `raw` is the offset without resistance when the pointer was at `anchor`; `band` is the
    /// `d` of the rubber band.
    Drag {
        anchor: f32,
        raw: f32,
        pointer: f32,
        band: f32,
    },
    Momentum(Momentum),
    /// The spring runs on the distance to `to`: far from 0 its `f32` steps would stall.
    Spring {
        distance: Spring1D,
        to: f32,
    },
}

/// Scroll position along one axis. The offset grows as the content moves towards the start.
#[derive(Debug, Clone)]
pub struct Scroller {
    content: f32,
    viewport: f32,
    offset: f32,
    motion: Motion,
    tracker: VelocityTracker,
}

impl Scroller {
    /// A resting scroller at offset 0.
    #[must_use]
    pub fn new(content: f32, viewport: f32) -> Self {
        let mut scroller = Self {
            content: 0.0,
            viewport: 0.0,
            offset: 0.0,
            motion: Motion::Rest,
            tracker: VelocityTracker::default(),
        };
        scroller.set_extent(content, viewport);
        scroller
    }

    /// Changes the sizes and keeps the offset; past a new limit it springs back.
    pub fn set_extent(&mut self, content: f32, viewport: f32) {
        let content = finite_or(content, self.content).clamp(0.0, MAX_SIZE);
        let viewport = finite_or(viewport, self.viewport).clamp(0.0, MAX_SIZE);
        if content == self.content && viewport == self.viewport {
            return;
        }
        (self.content, self.viewport) = (content, viewport);
        // Movement that the new limits do not touch goes on as it was: restarting a glide would
        // cap its speed. Momentum restarts when it is on or past a limit.
        let max = self.max_offset();
        match self.motion {
            Motion::Drag { pointer, .. } => self.anchor(pointer),
            Motion::Momentum(_) if 0.0 < self.offset && self.offset < max => {}
            Motion::Spring { distance, to } if self.offset == self.bounded(self.offset) => {
                if to != self.bounded(to) {
                    self.spring(self.bounded(to), distance.velocity, distance.omega);
                }
            }
            _ => self.release(self.velocity()),
        }
    }

    /// The shown offset; past a limit while dragged or bouncing.
    #[must_use]
    pub fn offset(&self) -> f32 {
        self.offset
    }

    /// The largest offset at rest.
    #[must_use]
    pub fn max_offset(&self) -> f32 {
        (self.content - self.viewport).max(0.0)
    }

    /// Where a glide ends; the shown offset when nothing glides.
    pub(crate) fn target(&self) -> f32 {
        match self.motion {
            Motion::Spring { to, .. } => to,
            _ => self.offset,
        }
    }

    /// Starts a drag, stopping any movement at the shown offset.
    pub fn begin_drag(&mut self, pointer: f32) {
        if pointer.is_finite() {
            self.tracker.reset(self.offset);
            self.anchor(pointer.clamp(-MAX_SIZE, MAX_SIZE));
        }
    }

    /// Moves the content with the pointer.
    pub fn drag_to(&mut self, to: f32) {
        let max = self.max_offset();
        if let Motion::Drag {
            anchor,
            raw,
            pointer,
            band,
        } = &mut self.motion
            && to.is_finite()
        {
            *pointer = to.clamp(-MAX_SIZE, MAX_SIZE);
            let free = *raw - (*pointer - *anchor);
            let inside = free.clamp(0.0, max);
            self.offset = inside + rubber_band(free - inside, *band);
        }
    }

    /// Lets go: momentum inside the limits, a spring back past them.
    pub fn end_drag(&mut self) {
        if self.is_dragging() {
            self.release(self.tracker.velocity());
        }
    }

    /// Glides `delta` px further; steps in quick succession add up.
    pub fn wheel(&mut self, delta: f32) {
        if delta.is_finite() {
            self.scroll_to(self.target() + delta);
        }
    }

    /// Glides to `offset`, kept within the limits. Ignored while dragging.
    pub fn scroll_to(&mut self, offset: f32) {
        if offset.is_finite() && !self.is_dragging() {
            self.spring(self.bounded(offset), self.velocity(), GLIDE_OMEGA);
        }
    }

    /// Advances by `dt_secs` seconds. Returns `false` at rest; keep stepping during a drag, as
    /// the velocity is measured here.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if dt_secs.is_finite() && dt_secs > 0.0 {
            match self.motion {
                Motion::Rest => {}
                Motion::Drag { .. } => self.tracker.push(dt_secs, self.offset),
                Motion::Momentum(mut m) => {
                    let edge = if m.velocity() > 0.0 {
                        self.max_offset()
                    } else {
                        0.0
                    };
                    if let Some(hit) = m.time_to(edge).filter(|&hit| hit <= dt_secs) {
                        m.step(hit);
                        self.offset = edge;
                        self.spring(edge, m.velocity(), BOUNCE_OMEGA);
                        return self.step(dt_secs - hit);
                    }
                    let moving = m.step(dt_secs);
                    self.offset = m.position();
                    self.motion = if moving {
                        Motion::Momentum(m)
                    } else {
                        Motion::Rest
                    };
                }
                Motion::Spring { mut distance, to } => {
                    let moving = distance.step(dt_secs);
                    self.offset = to + distance.value;
                    self.motion = if moving {
                        Motion::Spring { distance, to }
                    } else {
                        Motion::Rest
                    };
                }
            }
        }
        !matches!(self.motion, Motion::Rest)
    }

    /// Whether a drag is going on.
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        matches!(self.motion, Motion::Drag { .. })
    }

    fn bounded(&self, offset: f32) -> f32 {
        offset.clamp(0.0, self.max_offset())
    }

    fn velocity(&self) -> f32 {
        match self.motion {
            Motion::Rest => 0.0,
            Motion::Drag { .. } => self.tracker.velocity(),
            Motion::Momentum(m) => m.velocity(),
            Motion::Spring { distance, .. } => distance.velocity,
        }
    }

    /// Holds the content at the shown offset under `pointer`.
    fn anchor(&mut self, pointer: f32) {
        let edge = self.bounded(self.offset);
        let past = self.offset - edge;
        // The rubber band cannot show a whole viewport or more, which only `set_extent` leaves.
        let band = if past.abs() < self.viewport {
            self.viewport
        } else {
            2.0 * past.abs()
        };
        let mut raw = self.offset;
        if past != 0.0 {
            // The inverse of `rubber_band`.
            let (d, b) = (f64::from(band), f64::from(past));
            raw = edge + (d * b / (0.55 * (d - b.abs()))) as f32;
        }
        self.motion = Motion::Drag {
            anchor: pointer,
            raw,
            pointer,
            band,
        };
    }

    /// Goes on by itself from the shown offset with `velocity`.
    fn release(&mut self, velocity: f32) {
        let edge = self.bounded(self.offset);
        if self.offset == edge {
            let m = Momentum::new(self.offset, velocity, Deceleration::Normal);
            self.motion = if m.velocity() == 0.0 {
                Motion::Rest
            } else {
                Motion::Momentum(m)
            };
        } else {
            self.spring(edge, velocity, BOUNCE_OMEGA);
        }
    }

    fn spring(&mut self, target: f32, velocity: f32, omega: f32) {
        let past = (self.offset - self.bounded(self.offset)).abs();
        // A critically damped spring goes at most v / (omega e) further. Half the room left
        // keeps a bounce within half a viewport: nearer a whole one, a catch would feel stuck.
        let cap = (self.viewport - past).max(0.0) * omega * E * 0.5;
        let mut distance = Spring1D::new(self.offset - target, omega);
        distance.target = 0.0;
        distance.velocity = velocity.clamp(-cap, cap);
        if distance.is_settled() {
            self.offset = target;
            self.motion = Motion::Rest;
        } else {
            self.motion = Motion::Spring {
                distance,
                to: target,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::E;

    fn near(a: f32, b: f32, tol: f32) {
        assert!((a - b).abs() <= tol, "{a} != {b}");
    }

    /// The design's rubber band.
    fn band(x: f32, d: f32) -> f32 {
        d * (1.0 - 1.0 / (0.55 * x / d + 1.0))
    }

    /// Steps until rest, returning the lowest and highest offset seen.
    fn settle(s: &mut Scroller, dt: f32) -> (f32, f32) {
        let (mut low, mut high) = (s.offset(), s.offset());
        for _ in 0..20_000 {
            let moving = s.step(dt);
            (low, high) = (low.min(s.offset()), high.max(s.offset()));
            if !moving {
                return (low, high);
            }
        }
        panic!("never rests: {s:?}");
    }

    fn at(content: f32, viewport: f32, offset: f32) -> Scroller {
        let mut s = Scroller::new(content, viewport);
        s.scroll_to(offset);
        settle(&mut s, 0.01);
        assert_eq!(s.offset(), offset.clamp(0.0, s.max_offset()));
        s
    }

    /// Drags the content at `speed` px/s for 0.1 s and lets go.
    fn flick(s: &mut Scroller, speed: f32, fps: u16) {
        s.begin_drag(0.0);
        for i in 1..=fps / 10 {
            s.drag_to(-speed * f32::from(i) / f32::from(fps));
            assert!(s.step(1.0 / f32::from(fps)));
        }
        s.end_drag();
        assert!(!s.is_dragging());
    }

    #[test]
    fn dragging_follows_inside_and_resists_past_the_limits() {
        for (content, viewport) in [(1000.0, 400.0), (100.0, 400.0), (5000.0, 30.0)] {
            let mut s = Scroller::new(content, viewport);
            let max = (content - viewport).max(0.0);
            assert_eq!(s.max_offset(), max);
            s.begin_drag(500.0);
            assert!(s.is_dragging() && s.step(0.016));
            for moved in [
                10.0,
                -10.0,
                max,
                max + 1.0,
                max + 700.0,
                -700.0,
                1e12,
                -1e12,
                10.0,
                0.0,
            ] {
                s.drag_to(500.0 - moved);
                let inside = moved.clamp(0.0, max);
                let want = inside + band((moved - inside).abs(), viewport).copysign(moved - inside);
                near(s.offset(), want, 0.01);
                assert!(s.offset() >= -viewport && s.offset() <= max + viewport);
            }
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                s.drag_to(bad);
                near(s.offset(), 0.0, 0.01);
            }
        }
    }

    #[test]
    fn a_flick_rests_at_the_same_place_at_any_frame_rate() {
        for speed in [200.0, 1200.0, 6000.0] {
            for fps in [30, 60, 240] {
                let mut s = Scroller::new(100_000.0, 400.0);
                flick(&mut s, speed, fps);
                settle(&mut s, 1.0 / f32::from(fps));
                // Travel while dragging plus the closed-form momentum distance.
                let travel = speed * f32::from(fps / 10) / f32::from(fps);
                let want = travel + (speed - 5.0) / (-1000.0 * 0.998_f32.ln());
                near(s.offset(), want, 1.0);
            }
        }
    }

    #[test]
    fn a_pointer_held_still_leaves_no_momentum() {
        let mut s = at(10_000.0, 400.0, 100.0);
        s.begin_drag(0.0);
        for i in 1..=6 {
            s.drag_to(-20.0 * i as f32);
            s.step(0.016);
        }
        for _ in 0..10 {
            s.step(0.01);
        }
        s.end_drag();
        assert!(!s.step(0.016));
        near(s.offset(), 220.0, 0.01);
    }

    #[test]
    fn momentum_bounces_off_a_limit_the_same_at_any_frame_rate() {
        let k = 1000.0 * 0.998_f32.ln();
        for speed in [2000.0_f32, -2000.0, 19_000.0, -19_000.0] {
            for dt in [1.0 / 30.0, 1.0 / 240.0, 0.25] {
                let start = if speed > 0.0 { 100.0 } else { 500.0 };
                let edge = if speed > 0.0 { 600.0 } else { 0.0 };
                let mut s = at(1000.0, 400.0, start);
                flick(&mut s, speed, 100);
                let released = s.offset();
                let v0 = s.velocity();
                let at_edge = v0 + k * (edge - released);
                if (edge - released) * speed.signum() > 0.0 {
                    let cross = (at_edge / v0).ln() / k;
                    let carried = at_edge.clamp(-200.0 * 14.0 * E, 200.0 * 14.0 * E);
                    let mut mid = s.clone();
                    mid.step(cross * 0.5);
                    mid.step(cross * 0.5 + 0.1);
                    near(mid.offset(), edge + carried * 0.1 * (-1.4_f32).exp(), 0.5);
                }
                let (low, high) = settle(&mut s, dt);
                assert!(low >= -400.0 && high <= 1000.0, "{speed} {dt} {low} {high}");
                assert_eq!(s.offset(), edge);
            }
        }
    }

    #[test]
    fn release_past_a_limit_springs_back_within_one_viewport() {
        for (content, viewport) in [(1000.0, 400.0), (50.0, 200.0), (900.0, 20.0)] {
            for speed in [0.0, 500.0, 20_000.0, -20_000.0] {
                for past in [-1.0, 1.0] {
                    let mut s = Scroller::new(content, viewport);
                    let max = s.max_offset();
                    let edge = if past > 0.0 { max } else { 0.0 };
                    s = at(content, viewport, edge);
                    s.begin_drag(0.0);
                    s.drag_to(-past * 3.0 * viewport);
                    for i in 1..=5 {
                        s.drag_to(-past * 3.0 * viewport - speed * 0.01 * i as f32);
                        s.step(0.01);
                    }
                    // A fast drag back can leave the offset inside or past the other limit.
                    let released = s.offset();
                    s.end_drag();
                    let (low, high) = settle(&mut s, 1.0 / 60.0);
                    assert!(low >= -viewport && high <= max + viewport, "{low} {high}");
                    if released != released.clamp(0.0, max) {
                        assert_eq!(s.offset(), released.clamp(0.0, max));
                    }
                }
            }
        }
        // Without speed the return is the omega 14 spring.
        let mut s = Scroller::new(1000.0, 400.0);
        s.begin_drag(0.0);
        s.drag_to(200.0);
        let pulled = s.offset();
        s.end_drag();
        s.step(0.1);
        near(s.offset(), pulled * 2.4 * (-1.4_f32).exp(), 0.01);
    }

    #[test]
    fn catching_movement_makes_no_jump() {
        let movers: [fn(&mut Scroller); 4] = [
            |s| flick(s, 3000.0, 100),
            |s| flick(s, 15_000.0, 100),
            |s| s.scroll_to(500.0),
            |s| {
                s.begin_drag(0.0);
                s.drag_to(2000.0);
                s.end_drag();
            },
        ];
        for start in movers {
            for frames in [0, 1, 5, 9, 20] {
                let mut s = at(1000.0, 400.0, 300.0);
                start(&mut s);
                for _ in 0..frames {
                    s.step(1.0 / 60.0);
                }
                let shown = s.offset();
                s.begin_drag(77.0);
                assert_eq!(s.offset(), shown);
                s.drag_to(77.0);
                near(s.offset(), shown, 0.01);
                s.step(0.2);
                near(s.offset(), shown, 0.01);
            }
        }
    }

    #[test]
    fn content_shrunk_far_past_the_offset_is_caught_without_a_jump() {
        for viewport in [0.0, 50.0, 400.0] {
            let mut s = at(10_000.0, viewport, 5000.0);
            s.set_extent(1000.0, viewport);
            assert_eq!(s.offset(), 5000.0);
            s.begin_drag(0.0);
            s.drag_to(0.0);
            near(s.offset(), 5000.0, 0.01);
            s.drag_to(100.0);
            assert!(s.offset() < 5000.0 && s.offset() > s.max_offset());
            s.drag_to(0.0);
            near(s.offset(), 5000.0, 0.01);
            s.end_drag();
            settle(&mut s, 1.0 / 60.0);
            assert_eq!(s.offset(), s.max_offset());
        }
    }

    #[test]
    fn wheel_and_scroll_to_glide_bounded_and_add_up() {
        let mut s = Scroller::new(1000.0, 400.0);
        for (delta, target) in [(100.0, 100.0), (100.0, 200.0), (1e9, 600.0), (-50.0, 550.0)] {
            s.wheel(delta);
            s.step(0.001);
            let mut done = s.clone();
            settle(&mut done, 0.01);
            assert_eq!(done.offset(), target);
        }
        let mut s = Scroller::new(1000.0, 400.0);
        s.wheel(300.0);
        s.step(0.05);
        near(s.offset(), 300.0 - 300.0 * 2.2 * (-1.2_f32).exp(), 0.01);
        for (to, want) in [(-5.0, 0.0), (250.0, 250.0), (f32::MAX, 600.0)] {
            s.scroll_to(to);
            settle(&mut s, 0.01);
            assert_eq!(s.offset(), want);
        }
        s.begin_drag(0.0);
        s.wheel(-100.0);
        s.scroll_to(0.0);
        s.end_drag();
        assert!(!s.step(0.01));
        assert_eq!(s.offset(), 600.0);
        // A wheel step stops momentum and counts from the shown offset.
        let mut s = at(100_000.0, 400.0, 0.0);
        flick(&mut s, 3000.0, 100);
        s.step(0.1);
        let shown = s.offset();
        s.wheel(10.0);
        settle(&mut s, 0.01);
        assert_eq!(s.offset(), shown + 10.0);
    }

    #[test]
    fn set_extent_keeps_the_offset_and_returns_to_the_new_limit() {
        let mut s = at(1000.0, 400.0, 600.0);
        s.set_extent(800.0, 400.0);
        assert_eq!((s.offset(), s.max_offset()), (600.0, 400.0));
        settle(&mut s, 0.01);
        assert_eq!(s.offset(), 400.0);

        // Calling it every frame changes nothing.
        let movers: [fn(&mut Scroller); 2] = [|s| s.wheel(150.0), |s| flick(s, 9000.0, 100)];
        for start in movers {
            let mut a = at(2000.0, 400.0, 1000.0);
            start(&mut a);
            let mut b = a.clone();
            for _ in 0..200 {
                b.set_extent(2000.0, 400.0);
                assert_eq!(a.step(0.01), b.step(0.01));
                assert_eq!(a.offset(), b.offset());
            }
        }

        // A glide and momentum heading past a new limit end on it.
        for start in movers {
            let mut s = at(2000.0, 400.0, 1000.0);
            start(&mut s);
            s.set_extent(1500.0, 400.0);
            settle(&mut s, 0.01);
            assert_eq!(s.offset(), 1100.0);
        }

        // While dragging the shown offset stays, also past the new limit.
        let mut s = at(1000.0, 400.0, 600.0);
        s.begin_drag(0.0);
        s.set_extent(800.0, 400.0);
        assert_eq!(s.offset(), 600.0);
        s.drag_to(0.0);
        near(s.offset(), 600.0, 0.01);
    }

    #[test]
    fn odd_input_never_gives_a_non_finite_offset() {
        let odd = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MAX,
            f32::MIN,
            f32::MIN_POSITIVE,
            0.0,
            -1.0,
            700.0,
        ];
        for a in odd {
            for b in odd {
                let mut s = Scroller::new(a, b);
                s.drag_to(a);
                s.end_drag();
                assert!(!s.step(0.01) && s.offset() == 0.0);
                s.set_extent(1000.0, 400.0);
                s.set_extent(a, b);
                assert!(s.max_offset() >= 0.0 && s.max_offset().is_finite());
                s.wheel(a);
                s.step(b);
                s.begin_drag(a);
                s.drag_to(b);
                s.step(0.001);
                s.set_extent(b, a);
                s.end_drag();
                s.step(a);
                s.scroll_to(b);
                s.wheel(a);
                for _ in 0..5 {
                    s.step(0.01);
                    assert!(s.offset().is_finite(), "{a} {b} {s:?}");
                }
                settle(&mut s, 0.25);
                assert!(s.offset() >= 0.0 && s.offset() <= s.max_offset());
            }
        }
        let mut s = Scroller::new(1000.0, 400.0);
        s.set_extent(f32::NAN, 500.0);
        assert_eq!(s.max_offset(), 500.0);
        s.set_extent(-5.0, -5.0);
        assert_eq!(s.max_offset(), 0.0);
    }
}
