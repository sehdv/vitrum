//! Horizontal liquid-glass breadcrumb trail with a sliding hover pill lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::{Spring1D, SpringRect};

/// Interactive horizontal glass breadcrumb trail.
#[derive(Debug, Clone)]
pub struct GlassBreadcrumb {
    item_rects: Vec<UiRect>,
    hovered: Option<usize>,
    lens: SpringRect,
    lens_opacity: Spring1D,
}

impl GlassBreadcrumb {
    /// Creates a breadcrumb trail starting at `(x, y)` with `height`, `separator_gap`, and `widths`.
    #[must_use]
    pub fn new(x: f32, y: f32, height: f32, separator_gap: f32, widths: &[f32]) -> Self {
        let mut cur_x = finite_or(x, 0.0);
        let y = finite_or(y, 0.0);
        let h = finite_or(height, 28.0).max(16.0);
        let gap = finite_or(separator_gap, 14.0).max(0.0);
        let mut item_rects = Vec::with_capacity(widths.len());
        for &w in widths {
            let cw = finite_or(w, 48.0).max(16.0);
            item_rects.push(UiRect::new(cur_x, y, cw, h));
            cur_x += cw + gap;
        }
        let first = item_rects
            .first()
            .copied()
            .unwrap_or_else(|| UiRect::new(cur_x, y, 48.0, h));
        Self {
            item_rects,
            hovered: None,
            lens: SpringRect::new(first.x, first.y, first.width, first.height, 0.5 * h, 28.0),
            lens_opacity: Spring1D::new(0.0, 26.0),
        }
    }

    /// Number of crumbs.
    #[must_use]
    pub fn count(&self) -> usize {
        self.item_rects.len()
    }

    /// Processes pointer input. Returns `Some(crumb_index)` when a breadcrumb segment is clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        match event {
            PointerEvent::Move { x, y } => {
                self.hover(self.hit_crumb(x, y));
                None
            }
            PointerEvent::Down { x, y } => self.hit_crumb(x, y),
            PointerEvent::Leave => {
                self.hover(None);
                None
            }
            PointerEvent::Up { .. } => None,
        }
    }

    /// Moves the hovered crumb with Left and Right (no wrapping), Home and End;
    /// with none hovered, Right starts at the first and Left at the last. Returns
    /// `Some(crumb_index)` when Enter or Space clicks the hovered crumb.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.item_rects.len().checked_sub(1)?;
        let index = match key {
            KeyCode::Left => self.hovered.map_or(last, |i| i.saturating_sub(1)),
            KeyCode::Right => self.hovered.map_or(0, |i| (i + 1).min(last)),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Enter | KeyCode::Space => return self.hovered,
            _ => return None,
        };
        self.hover(Some(index));
        None
    }

    /// Advances hover lens springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.lens.step(dt_secs);
        let b = self.lens_opacity.step(dt_secs);
        a || b
    }

    /// Returns the GPU-ready [`LensSpec`] for the hovered breadcrumb pill, if visible.
    #[must_use]
    pub fn hover_lens(&self) -> Option<LensSpec> {
        let op = self.lens_opacity.value.clamp(0.0, 1.0);
        if op <= 0.005 {
            return None;
        }
        Some(LensSpec {
            x: self.lens.x.value,
            y: self.lens.y.value,
            width: self.lens.width.value.max(1.0),
            height: self.lens.height.value.max(1.0),
            corner_radius: self.lens.radius.value,
            opacity: op,
            refraction_boost: 1.3,
            rim_boost: 1.4,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn hover(&mut self, crumb: Option<usize>) {
        self.hovered = crumb;
        if let Some(idx) = crumb {
            let r = self.item_rects[idx];
            self.lens
                .set_target(r.x, r.y, r.width, r.height, 0.5 * r.height);
            self.lens_opacity.set_target(1.0);
        } else {
            self.lens_opacity.set_target(0.0);
        }
    }

    fn hit_crumb(&self, x: f32, y: f32) -> Option<usize> {
        self.item_rects
            .iter()
            .position(|r| r.hit_test(x, y, 0.5 * r.height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadcrumb_slides_hover_lens_and_clicks_target_segment() {
        let mut bc = GlassBreadcrumb::new(10.0, 10.0, 28.0, 12.0, &[50.0, 70.0, 60.0]);
        bc.on_pointer(PointerEvent::Move { x: 95.0, y: 24.0 });
        for _ in 0..60 {
            bc.step(1.0 / 60.0);
        }
        let lens = bc.hover_lens().expect("hovered crumb lens");
        assert!((lens.width - 70.0).abs() < 0.5);
        assert_eq!(
            bc.on_pointer(PointerEvent::Down { x: 95.0, y: 24.0 }),
            Some(1)
        );
    }
}
