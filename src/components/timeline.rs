//! Interactive horizontal liquid-glass scrubber timeline with snap markers.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Events emitted by [`GlassTimeline`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimelineEvent {
    Scrubbed(f32),
    MarkerSelected(usize, f32),
}

/// Interactive timeline bar with clickable chapter markers and a spring-magnified playhead lens.
#[derive(Debug, Clone)]
pub struct GlassTimeline {
    bounds: UiRect,
    progress: f32,
    markers: Vec<f32>,
    dragging: bool,
    playhead: Spring1D,
}

impl GlassTimeline {
    /// Creates a timeline spanning `bounds` with normalized markers in `0.0..=1.0`.
    #[must_use]
    pub fn new(bounds: UiRect, initial_progress: f32, markers: Vec<f32>) -> Self {
        let p = finite_or(initial_progress, 0.0).clamp(0.0, 1.0);
        let mut markers: Vec<f32> = markers
            .into_iter()
            .filter(|m| m.is_finite())
            .map(|m| m.clamp(0.0, 1.0))
            .collect();
        markers.sort_by(f32::total_cmp);
        Self {
            bounds,
            progress: p,
            markers,
            dragging: false,
            playhead: Spring1D::new(p, 32.0),
        }
    }

    /// Processes pointer input for chapter snapping and smooth timeline scrubbing.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<TimelineEvent> {
        match event {
            PointerEvent::Down { x, y } => {
                let hit_rect = UiRect::new(
                    self.bounds.x - 10.0,
                    self.bounds.y - 10.0,
                    self.bounds.width + 20.0,
                    self.bounds.height + 20.0,
                );
                if !hit_rect.hit_test(x, y, 8.0) {
                    return None;
                }
                let t = self.x_to_t(x)?;
                if let Some((idx, m)) = self.nearest_marker(t, 0.03) {
                    self.progress = m;
                    self.playhead.set_target(m);
                    self.dragging = true;
                    return Some(TimelineEvent::MarkerSelected(idx, m));
                }
                self.dragging = true;
                self.progress = t;
                self.playhead.set_target(t);
                Some(TimelineEvent::Scrubbed(t))
            }
            PointerEvent::Move { x, .. } if self.dragging => {
                let t = self.x_to_t(x)?;
                self.progress = t;
                self.playhead.set_target(t);
                Some(TimelineEvent::Scrubbed(t))
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.dragging = false;
                None
            }
            PointerEvent::Move { .. } => None,
        }
    }

    /// Processes a key: arrows seek by 0.01, page keys by 0.1, `Home` and `End` jump to
    /// the ends. Keys do not snap to markers. Returns `Scrubbed` when the progress changed.
    pub fn on_key(&mut self, key: KeyCode) -> Option<TimelineEvent> {
        let next = match key {
            KeyCode::Right | KeyCode::Up => self.progress + 0.01,
            KeyCode::Left | KeyCode::Down => self.progress - 0.01,
            KeyCode::PageUp => self.progress + 0.1,
            KeyCode::PageDown => self.progress - 0.1,
            KeyCode::Home => 0.0,
            KeyCode::End => 1.0,
            _ => return None,
        };
        // Summed steps miss the ends by rounding; snap within 1e-4, as the sliders do.
        let next = if next < 1e-4 {
            0.0
        } else if next > 1.0 - 1e-4 {
            1.0
        } else {
            next
        };
        if next == self.progress {
            return None;
        }
        self.progress = next;
        self.playhead.set_target(next);
        Some(TimelineEvent::Scrubbed(next))
    }

    /// Advances the playhead spring by `dt_secs`. Returns `true` while sliding.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.playhead.step(dt_secs)
    }

    /// Returns the normalized progress (`0.0..=1.0`).
    #[must_use]
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// Emits the playhead [`LensSpec`], swelling slightly while scrubbing.
    #[must_use]
    pub fn playhead_lens(&self) -> LensSpec {
        let d = if self.dragging { 24.0 } else { 18.0 };
        let t = self.playhead.value.clamp(0.0, 1.0);
        let cx = self.bounds.x + t * self.bounds.width;
        let cy = self.bounds.y + 0.5 * self.bounds.height;
        LensSpec {
            x: cx - 0.5 * d,
            y: cy - 0.5 * d,
            width: d,
            height: d,
            corner_radius: 0.5 * d,
            opacity: 1.0,
            refraction_boost: if self.dragging { 1.7 } else { 1.3 },
            rim_boost: if self.dragging { 1.8 } else { 1.4 },
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn nearest_marker(&self, t: f32, tolerance: f32) -> Option<(usize, f32)> {
        self.markers
            .iter()
            .enumerate()
            .filter(|&(_, &m)| (m - t).abs() <= tolerance)
            .min_by(|a, b| (a.1 - t).abs().total_cmp(&(b.1 - t).abs()))
            .map(|(i, &m)| (i, m))
    }

    fn x_to_t(&self, x: f32) -> Option<f32> {
        let b = self.bounds;
        // The fields are public, and the press hit rectangle sanitizes them away.
        let finite = [x, b.x, b.y, b.width, b.height]
            .iter()
            .all(|v| v.is_finite());
        if !finite || b.width <= 0.0 {
            return None;
        }
        Some(((x - b.x) / b.width).clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_snaps_to_marker_and_scrubs_playhead() {
        let mut tl = GlassTimeline::new(
            UiRect::new(0.0, 20.0, 200.0, 12.0),
            0.0,
            vec![0.5, 0.25, f32::NAN],
        );
        // Click near 0.25 (x = 52)
        assert_eq!(
            tl.on_pointer(PointerEvent::Down { x: 52.0, y: 26.0 }),
            Some(TimelineEvent::MarkerSelected(0, 0.25))
        );
        // Drag to 0.90 (x = 180)
        assert_eq!(
            tl.on_pointer(PointerEvent::Move { x: 180.0, y: 26.0 }),
            Some(TimelineEvent::Scrubbed(0.9))
        );
        tl.step(0.15);
        assert!(tl.playhead_lens().x > 100.0);
        assert_eq!(
            tl.on_pointer(PointerEvent::Move {
                x: f32::NAN,
                y: 26.0
            }),
            None
        );
        assert!((tl.progress() - 0.9).abs() < 1e-5);
    }
}
