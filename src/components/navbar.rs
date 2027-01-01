//! Horizontal liquid-glass navigation bar with a morphing active-item refractive lens.

use crate::components::{PointerEvent, UiRect};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::SpringRect;

/// Floating liquid-glass navbar supporting variable-width items and a morphing pill lens.
#[derive(Debug, Clone)]
pub struct GlassNavbar {
    bounds: UiRect,
    item_rects: Vec<UiRect>,
    active: usize,
    hovered: Option<usize>,
    lens: SpringRect,
}

impl GlassNavbar {
    /// Creates a navbar from explicit item widths inside `bounds` (horizontally centered).
    #[must_use]
    pub fn from_widths(bounds: UiRect, widths: &[f32], gap: f32, active: usize) -> Self {
        let gap = if gap.is_finite() { gap.max(0.0) } else { 0.0 };
        let pad_y = (bounds.height * 0.14).clamp(2.0, 8.0);
        let item_h = (bounds.height - 2.0 * pad_y).max(12.0);

        let clean_widths: Vec<f32> = if widths.is_empty() {
            vec![bounds.width.max(24.0)]
        } else {
            widths
                .iter()
                .map(|&w| if w.is_finite() { w.max(16.0) } else { 48.0 })
                .collect()
        };

        let total_w: f32 =
            clean_widths.iter().sum::<f32>() + gap * (clean_widths.len().saturating_sub(1) as f32);
        let mut x = bounds.x + 0.5 * (bounds.width - total_w);
        let y = bounds.y + pad_y;
        let mut item_rects = Vec::with_capacity(clean_widths.len());
        for w in clean_widths {
            item_rects.push(UiRect::new(x, y, w, item_h));
            x += w + gap;
        }

        let active = active.min(item_rects.len() - 1);
        let r = item_rects[active];
        Self {
            bounds,
            item_rects,
            active,
            hovered: None,
            lens: SpringRect::new(r.x, r.y, r.width, r.height, 0.5 * r.height, 26.0),
        }
    }

    /// Selects navbar item `index` and morphs the active glass lens to its width & position.
    pub fn set_active(&mut self, index: usize) -> bool {
        let idx = index.min(self.item_rects.len() - 1);
        if idx == self.active {
            return false;
        }
        self.active = idx;
        let r = self.item_rects[idx];
        self.lens
            .set_target(r.x, r.y, r.width, r.height, 0.5 * r.height);
        true
    }

    /// Processes pointer input, returning `Some(new_active)` when a navbar item is clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        match event {
            PointerEvent::Move { x, y } => {
                self.hovered = self.hit_item(x, y);
                None
            }
            PointerEvent::Down { x, y } => {
                let idx = self.hit_item(x, y)?;
                self.set_active(idx).then_some(idx)
            }
            PointerEvent::Up { .. } => None,
            PointerEvent::Leave => {
                self.hovered = None;
                None
            }
        }
    }

    /// Moves the active item: Left and Right to the previous and next one (both
    /// wrap), Home/End to the first and last. Returns the new index, or `None`
    /// when the active item does not change.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.item_rects.len() - 1;
        let index = match key {
            KeyCode::Left => self.active.checked_sub(1).unwrap_or(last),
            KeyCode::Right if self.active == last => 0,
            KeyCode::Right => self.active + 1,
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return None,
        };
        self.set_active(index).then_some(index)
    }

    /// Advances the morphing lens spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.lens.step(dt_secs)
    }

    /// Returns the navbar container bounds.
    #[must_use]
    pub fn bounds(&self) -> UiRect {
        self.bounds
    }

    /// Returns the active item index.
    #[must_use]
    pub fn active(&self) -> usize {
        self.active
    }

    /// Returns the currently hovered item index, if any.
    #[must_use]
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// Returns the number of items, at least one.
    #[must_use]
    pub fn count(&self) -> usize {
        self.item_rects.len()
    }

    /// Returns the GPU-ready [`LensSpec`] for the morphing active navbar pill.
    #[must_use]
    pub fn active_lens(&self) -> LensSpec {
        LensSpec {
            x: self.lens.x.value,
            y: self.lens.y.value,
            width: self.lens.width.value.max(1.0),
            height: self.lens.height.value.max(1.0),
            corner_radius: self.lens.radius.value,
            opacity: 1.0,
            refraction_boost: 1.35,
            rim_boost: 1.4,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn hit_item(&self, x: f32, y: f32) -> Option<usize> {
        self.item_rects
            .iter()
            .position(|r| r.hit_test(x, y, 0.5 * r.height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_navbar_morphs_lens_width_between_variable_width_items() {
        let mut nav = GlassNavbar::from_widths(
            UiRect::new(0.0, 0.0, 400.0, 48.0),
            &[60.0, 120.0, 80.0],
            8.0,
            0,
        );
        assert!((nav.active_lens().width - 60.0).abs() < 0.1);

        assert!(nav.set_active(1));
        for _ in 0..90 {
            nav.step(1.0 / 60.0);
        }
        assert!((nav.active_lens().width - 120.0).abs() < 0.2);
    }
}
