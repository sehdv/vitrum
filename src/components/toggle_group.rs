//! Liquid glass toggle group: joined buttons, any number of them on.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect};
use crate::lens::{LensSpec, MAX_LENSES};
use crate::spring::Spring1D;

/// One option's state and the lens it can draw.
#[derive(Debug, Clone, Copy)]
struct Segment {
    on: bool,
    left: Spring1D,
    right: Spring1D,
    opacity: Spring1D,
}

/// Row of joined glass buttons, such as bold, italic and underline.
#[derive(Debug, Clone)]
pub struct GlassToggleGroup {
    bounds: UiRect,
    segments: Vec<Segment>,
    focused: usize,
    pressed: Option<usize>,
}

impl GlassToggleGroup {
    /// Creates a group of `count` equal-width options (1 to [`MAX_LENSES`]), all off.
    #[must_use]
    pub fn new(bounds: UiRect, count: usize) -> Self {
        let off = Segment {
            on: false,
            left: Spring1D::new(bounds.x, 26.0),
            right: Spring1D::new(bounds.x, 26.0),
            opacity: Spring1D::new(0.0, 26.0),
        };
        Self {
            bounds,
            segments: vec![off; count.clamp(1, MAX_LENSES)],
            focused: 0,
            pressed: None,
        }
    }

    /// Returns the number of options.
    #[must_use]
    pub fn count(&self) -> usize {
        self.segments.len()
    }

    /// Returns whether option `i` is on.
    #[must_use]
    pub fn is_on(&self, i: usize) -> bool {
        self.segments.get(i).is_some_and(|s| s.on)
    }

    /// Switches option `i` on or off. An `i` out of range does nothing.
    pub fn set_on(&mut self, i: usize, on: bool) {
        let Some(segment) = self.segments.get_mut(i) else {
            return;
        };
        if segment.on == on {
            return;
        }
        segment.on = on;
        let neighbours = [i.checked_sub(1), Some(i + 1)].map(|n| {
            n.and_then(|n| self.segments.get(n))
                .filter(|s| s.on)
                .copied()
        });
        let mut neighbours = neighbours.into_iter().flatten();
        let own = self.segments[i];
        let mut appearing = false;
        if !on {
            // Glass a neighbour draws too can go at once: its edge then slides away.
            let covered = neighbours.any(|n| {
                n.left.value <= own.left.value
                    && n.right.value >= own.right.value
                    && n.opacity.value >= own.opacity.value
            });
            if covered {
                self.segments[i].opacity.snap(0.0);
            } else {
                self.segments[i].opacity.set_target(0.0);
            }
        } else if own.opacity.value == 0.0 {
            // A hidden lens starts as a copy of its neighbour's and slides out from there.
            match neighbours.next() {
                Some(n) => self.segments[i] = Segment { on, ..n },
                None => appearing = true,
            }
        }
        self.retarget();
        if appearing {
            let segment = &mut self.segments[i];
            segment.left.snap(segment.left.target);
            segment.right.snap(segment.right.target);
        }
    }

    /// Returns the option that has keyboard focus.
    #[must_use]
    pub fn focused(&self) -> usize {
        self.focused
    }

    /// A press and release on the same option toggles and focuses it. Returns
    /// that option.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        match event {
            PointerEvent::Down { x, y } => self.pressed = self.hit(x, y),
            PointerEvent::Up { x, y } => {
                let i = self.pressed.take()?;
                if self.hit(x, y) == Some(i) {
                    self.focused = i;
                    self.set_on(i, !self.is_on(i));
                    return Some(i);
                }
            }
            PointerEvent::Leave => self.pressed = None,
            PointerEvent::Move { .. } => {}
        }
        None
    }

    /// Left and Right move the focus and stop at the ends, Home and End go to
    /// the ends, Space and Enter toggle the focused option. Returns the option
    /// whose state changed.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.segments.len() - 1;
        match key {
            KeyCode::Left => self.focused = self.focused.saturating_sub(1),
            KeyCode::Right => self.focused = (self.focused + 1).min(last),
            KeyCode::Home => self.focused = 0,
            KeyCode::End => self.focused = last,
            KeyCode::Space | KeyCode::Enter => {
                self.set_on(self.focused, !self.is_on(self.focused));
                return Some(self.focused);
            }
            _ => {}
        }
        None
    }

    /// Advances spring physics by `dt_secs`. Returns `true` while moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.segments.iter_mut().fold(false, |moving, s| {
            s.left.step(dt_secs) | s.right.step(dt_secs) | s.opacity.step(dt_secs) | moving
        })
    }

    /// One lens per run of neighbouring options that are on. While runs change,
    /// they overlap and fade, never more than one per option.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let mut lenses = Vec::new();
        for s in self.segments.iter().filter(|s| s.opacity.value > 0.0) {
            let mut lens = LensSpec::capsule(
                s.left.value,
                self.bounds.y,
                s.right.value - s.left.value,
                self.bounds.height,
            );
            lens.opacity = s.opacity.value.min(1.0);
            // The options of a settled run all draw the same lens.
            if !lenses.contains(&lens) {
                lenses.push(lens);
            }
        }
        lenses
    }

    /// Sends the lens of every on option to the edges of its run.
    fn retarget(&mut self) {
        let cell = self.bounds.width / self.segments.len() as f32;
        let mut start = 0;
        for run in self.segments.chunk_by_mut(|a, b| a.on == b.on) {
            let end = start + run.len();
            for s in run.iter_mut().filter(|s| s.on) {
                s.left.set_target(self.bounds.x + cell * start as f32);
                s.right.set_target(self.bounds.x + cell * end as f32);
                s.opacity.set_target(1.0);
            }
            start = end;
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if !self.bounds.hit_test(x, y, 0.5 * self.bounds.height) {
            return None;
        }
        let count = self.segments.len();
        let rel = (x - self.bounds.x) / self.bounds.width;
        Some(((rel * count as f32).max(0.0) as usize).min(count - 1))
    }
}
