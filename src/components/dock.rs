//! Floating liquid-glass dock with parabolic cursor magnification and sliding hover lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Horizontal floating glass dock with smooth parabolic icon magnification and a hover lens.
#[derive(Debug, Clone)]
pub struct GlassDock {
    bounds: UiRect,
    item_count: usize,
    base_icon_px: f32,
    max_scale: f32,
    influence_radius: f32,
    cursor_x: Option<f32>,
    scales: Vec<Spring1D>,
    hovered: Option<usize>,
}

impl GlassDock {
    /// Creates a floating glass dock with `item_count` (>= 1) icon slots.
    #[must_use]
    pub fn new(bounds: UiRect, item_count: usize, max_scale: f32) -> Self {
        let item_count = item_count.max(1);
        let max_scale = finite_or(max_scale, 1.55).clamp(1.0, 2.5);
        let base_icon_px = (bounds.width / item_count as f32)
            .min(bounds.height)
            .max(16.0);
        Self {
            bounds,
            item_count,
            base_icon_px,
            max_scale,
            influence_radius: base_icon_px * 2.4,
            cursor_x: None,
            scales: (0..item_count).map(|_| Spring1D::new(1.0, 26.0)).collect(),
            hovered: None,
        }
    }

    /// Processes pointer input, returning `Some(clicked_index)` on click.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let r = 0.5 * self.bounds.height;
        match event {
            PointerEvent::Move { x, y } => {
                if self.bounds.hit_test(x, y, r) {
                    self.cursor_x = Some(x);
                    self.hovered = self.nearest_item(x);
                } else {
                    self.cursor_x = None;
                    self.hovered = None;
                }
                self.recompute_targets();
                None
            }
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, r) {
                    self.nearest_item(x)
                } else {
                    None
                }
            }
            PointerEvent::Up { .. } => None,
            PointerEvent::Leave => {
                self.cursor_x = None;
                self.hovered = None;
                self.recompute_targets();
                None
            }
        }
    }

    /// Processes a key, returning `Some(clicked_index)` on Enter or Space over a hovered item.
    ///
    /// Arrows (wrapping), Home and End move the hover as the pointer would; Escape leaves.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.item_count - 1;
        let index = match key {
            KeyCode::Right => self.hovered.map_or(0, |i| (i + 1) % self.item_count),
            KeyCode::Left => self.hovered.and_then(|i| i.checked_sub(1)).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Enter | KeyCode::Space => return self.hovered,
            KeyCode::Escape => return self.on_pointer(PointerEvent::Leave),
            _ => return None,
        };
        let x = self.item_center_x(index);
        let [_, y] = self.bounds.center();
        self.on_pointer(PointerEvent::Move { x, y })
    }

    /// Advances all icon magnification springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let mut moving = false;
        for s in &mut self.scales {
            if s.step(dt_secs) {
                moving = true;
            }
        }
        moving
    }

    /// Returns the current animated scale (`1.0..=max_scale`) for each dock item.
    #[must_use]
    pub fn item_scales(&self) -> Vec<f32> {
        self.scales.iter().map(|s| s.value).collect()
    }

    /// Returns a floating refractive [`LensSpec`] highlighting the currently hovered dock icon.
    #[must_use]
    pub fn hover_lens(&self) -> Option<LensSpec> {
        let idx = self.hovered?;
        let cx = self.item_center_x(idx);
        let s = self.scales[idx].value;
        let size = (self.base_icon_px * 0.88 * s).max(16.0);
        let cy = self.bounds.y + 0.5 * self.bounds.height;
        Some(LensSpec {
            x: cx - 0.5 * size,
            y: cy - 0.5 * size,
            width: size,
            height: size,
            corner_radius: size * 0.28,
            opacity: 1.0,
            refraction_boost: 1.4,
            rim_boost: 1.5,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn item_center_x(&self, index: usize) -> f32 {
        let slot_w = self.bounds.width / self.item_count as f32;
        self.bounds.x + slot_w * (index as f32 + 0.5)
    }

    fn nearest_item(&self, x: f32) -> Option<usize> {
        if !x.is_finite() || self.bounds.width <= 0.0 {
            return None;
        }
        let rel = ((x - self.bounds.x) / self.bounds.width).clamp(0.0, 0.9999);
        Some(((rel * self.item_count as f32) as usize).min(self.item_count - 1))
    }

    fn recompute_targets(&mut self) {
        let slot_w = self.bounds.width / self.item_count as f32;
        let origin_x = self.bounds.x;
        let influence = self.influence_radius;
        let max_scale = self.max_scale;
        let cursor_x = self.cursor_x;
        for (i, spring) in self.scales.iter_mut().enumerate() {
            let target = match cursor_x {
                Some(cx) => {
                    let center_x = origin_x + slot_w * (i as f32 + 0.5);
                    let dist = (cx - center_x).abs();
                    let t = (1.0 - dist / influence).clamp(0.0, 1.0);
                    // Smooth cosine bell curve for authentic dock magnification.
                    let bell = 0.5 * (1.0 - (std::f32::consts::PI * t).cos());
                    1.0 + (max_scale - 1.0) * bell
                }
                None => 1.0,
            };
            spring.set_target(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_dock_magnifies_hovered_item_more_than_distant_neighbors() {
        let mut dock = GlassDock::new(UiRect::new(0.0, 0.0, 320.0, 64.0), 5, 1.6);
        dock.on_pointer(PointerEvent::Move { x: 160.0, y: 32.0 });
        for _ in 0..90 {
            dock.step(1.0 / 60.0);
        }
        let scales = dock.item_scales();
        assert!(scales[2] > 1.5, "center icon should peak, got {:?}", scales);
        assert!(scales[2] > scales[1] && scales[1] > scales[0]);
        assert!(dock.hover_lens().is_some());

        dock.on_pointer(PointerEvent::Leave);
        assert!(dock.hover_lens().is_none());
    }
}
