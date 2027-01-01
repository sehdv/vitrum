//! Circular liquid-glass color swatch picker with spring-animated selection ring lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Row of circular glass color swatches with a spring-sliding selection ring lens.
#[derive(Debug, Clone)]
pub struct GlassColorSwatch {
    origin: [f32; 2],
    swatch_diameter: f32,
    gap: f32,
    colors: Vec<[f32; 3]>,
    selected: usize,
    ring_x: Spring1D,
}

impl GlassColorSwatch {
    /// Creates a horizontal swatch row from `colors` (sRGB `[0, 1]`).
    #[must_use]
    pub fn new(origin: [f32; 2], swatch_diameter: f32, gap: f32, colors: Vec<[f32; 3]>) -> Self {
        let origin = [finite_or(origin[0], 0.0), finite_or(origin[1], 0.0)];
        let swatch_diameter = finite_or(swatch_diameter, 28.0).clamp(12.0, 96.0);
        let gap = finite_or(gap, 10.0).clamp(2.0, 48.0);
        let colors = if colors.is_empty() {
            vec![[0.2, 0.5, 1.0]]
        } else {
            colors
                .into_iter()
                .map(|c| {
                    [
                        finite_or(c[0], 0.0).clamp(0.0, 1.0),
                        finite_or(c[1], 0.0).clamp(0.0, 1.0),
                        finite_or(c[2], 0.0).clamp(0.0, 1.0),
                    ]
                })
                .collect()
        };
        let start_x = origin[0] + 0.5 * swatch_diameter;
        Self {
            origin,
            swatch_diameter,
            gap,
            colors,
            selected: 0,
            ring_x: Spring1D::new(start_x, 28.0),
        }
    }

    /// Selects swatch `index` (clamped to valid range).
    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.colors.len() - 1);
        self.ring_x.set_target(self.center_x(self.selected));
    }

    /// Processes pointer clicks. Returns `Some(selected_index)` when a swatch is clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        let r = 0.5 * self.swatch_diameter;
        let cy = self.origin[1] + r;
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        for i in 0..self.colors.len() {
            let cx = self.center_x(i);
            let dx = x - cx;
            let dy = y - cy;
            if dx * dx + dy * dy <= r * r {
                self.select(i);
                return Some(i);
            }
        }
        None
    }

    /// Moves the selection: Right/Down to the next swatch and Left/Up to the
    /// previous one (both wrap), Home/End to the first and last. Returns the
    /// new index, or `None` when the selection does not change.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.colors.len() - 1;
        let index = match key {
            KeyCode::Right | KeyCode::Down if self.selected == last => 0,
            KeyCode::Right | KeyCode::Down => self.selected + 1,
            KeyCode::Left | KeyCode::Up => self.selected.checked_sub(1).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return None,
        };
        if index == self.selected {
            return None;
        }
        self.select(index);
        Some(index)
    }

    /// Advances the selection ring spring by `dt_secs`. Returns `true` while moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.ring_x.step(dt_secs)
    }

    /// Returns the number of swatches.
    #[must_use]
    pub fn count(&self) -> usize {
        self.colors.len()
    }

    /// Returns `(selected_index, selected_rgb)`.
    #[must_use]
    pub fn selected(&self) -> (usize, [f32; 3]) {
        (self.selected, self.colors[self.selected])
    }

    /// Returns the bounding rectangle of swatch `index`.
    #[must_use]
    pub fn swatch_rect(&self, index: usize) -> Option<UiRect> {
        if index >= self.colors.len() {
            return None;
        }
        let cx = self.center_x(index);
        let r = 0.5 * self.swatch_diameter;
        Some(UiRect::new(
            cx - r,
            self.origin[1],
            self.swatch_diameter,
            self.swatch_diameter,
        ))
    }

    /// Emits the GPU [`LensSpec`] for the animated selection ring.
    #[must_use]
    pub fn selection_lens(&self) -> LensSpec {
        let pad = 4.0;
        let d = self.swatch_diameter + 2.0 * pad;
        let r = 0.5 * d;
        LensSpec {
            x: self.ring_x.value - r,
            y: self.origin[1] - pad,
            width: d,
            height: d,
            corner_radius: r,
            opacity: 1.0,
            refraction_boost: 1.45,
            rim_boost: 1.6,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn center_x(&self, index: usize) -> f32 {
        self.origin[0]
            + 0.5 * self.swatch_diameter
            + index as f32 * (self.swatch_diameter + self.gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_swatch_selects_via_click_and_slides_ring() {
        let mut picker = GlassColorSwatch::new(
            [10.0, 20.0],
            24.0,
            8.0,
            vec![[1.0, 0.2, 0.2], [0.2, 0.8, 0.3], [0.2, 0.4, 1.0]],
        );
        let target_x = 10.0 + 12.0 + 2.0 * 32.0; // swatch 2 center
        assert_eq!(
            picker.on_pointer(PointerEvent::Down {
                x: target_x,
                y: 32.0
            }),
            Some(2)
        );
        assert_eq!(picker.selected(), (2, [0.2, 0.4, 1.0]));
        let before = picker.selection_lens().x;
        picker.step(0.12);
        assert!(picker.selection_lens().x > before);
    }

    #[test]
    fn keys_move_wrap_and_stop() {
        use KeyCode::{Down, End, Home, Left, Right, Up};
        // (count, start, key, expected new index)
        let cases = [
            (5, 0, Right, Some(1)),
            (5, 4, Right, Some(0)),
            (5, 2, Down, Some(3)),
            (5, 0, Left, Some(4)),
            (5, 2, Up, Some(1)),
            (5, 3, Home, Some(0)),
            (5, 1, End, Some(4)),
            (5, 0, Home, None),
            (5, 4, End, None),
            (2, 1, Down, Some(0)),
            (1, 0, Right, None),
            (1, 0, Up, None),
            (5, 2, KeyCode::Enter, None),
        ];
        for (count, start, key, want) in cases {
            let mut s = GlassColorSwatch::new([0.0, 0.0], 24.0, 8.0, vec![[0.5; 3]; count]);
            s.select(start);
            assert_eq!(s.on_key(key), want, "{count} {start} {key:?}");
            assert_eq!(
                s.selected().0,
                want.unwrap_or(start),
                "{count} {start} {key:?}"
            );
        }
    }
}
