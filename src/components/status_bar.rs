//! Multi-slot liquid-glass status bar with clickable pill segments.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Slot alignment inside a [`GlassStatusBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSlot {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone)]
struct PillItem {
    rect: UiRect,
    slot: StatusSlot,
    hover: Spring1D,
}

/// Horizontal liquid-glass status bar hosting clickable left/center/right glass pills.
#[derive(Debug, Clone)]
pub struct GlassStatusBar {
    bounds: UiRect,
    items: Vec<PillItem>,
    hovered: Option<usize>,
}

impl GlassStatusBar {
    /// Creates an empty status bar spanning `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect) -> Self {
        Self {
            bounds,
            items: Vec::new(),
            hovered: None,
        }
    }

    /// Appends a clickable pill of `width` pixels into `slot` and returns its index.
    pub fn push_pill(&mut self, slot: StatusSlot, width: f32) -> usize {
        let w = finite_or(width, 64.0).clamp(24.0, self.bounds.width.max(24.0));
        let h = (self.bounds.height - 6.0).max(16.0);
        let y = self.bounds.y + 0.5 * (self.bounds.height - h);
        let idx = self.items.len();
        self.items.push(PillItem {
            rect: UiRect::new(self.bounds.x, y, w, h),
            slot,
            hover: Spring1D::new(0.0, 28.0),
        });
        self.relayout();
        idx
    }

    /// Processes pointer input. Returns `Some(index)` when a pill is clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        match event {
            PointerEvent::Move { x, y } => {
                self.hovered = self.hit_index(x, y);
                self.sync_targets();
                None
            }
            PointerEvent::Down { x, y } => {
                self.hovered = self.hit_index(x, y);
                self.sync_targets();
                self.hovered
            }
            PointerEvent::Leave => {
                self.hovered = None;
                self.sync_targets();
                None
            }
            PointerEvent::Up { .. } => None,
        }
    }

    /// Processes a key. Arrows, Home and End move the hover in on-screen order;
    /// Enter and Space return `Some(index)` of the hovered pill, as a click does.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        if matches!(key, KeyCode::Enter | KeyCode::Space) {
            return self.hovered;
        }
        // Stable sort: push order is kept within a slot.
        let mut order: Vec<usize> = (0..self.items.len()).collect();
        order.sort_by_key(|&i| self.items[i].slot as u8);
        let last = order.len().checked_sub(1)?;
        let at = self
            .hovered
            .and_then(|h| order.iter().position(|&i| i == h));
        let next = match key {
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Right => at.map_or(0, |p| (p + 1) % order.len()),
            KeyCode::Left => at.and_then(|p| p.checked_sub(1)).unwrap_or(last),
            _ => return None,
        };
        self.hovered = Some(order[next]);
        self.sync_targets();
        None
    }

    /// Advances pill hover springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let mut active = false;
        for item in &mut self.items {
            if item.hover.step(dt_secs) {
                active = true;
            }
        }
        active
    }

    /// Returns the currently hovered pill index, if any.
    #[must_use]
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// Returns the number of pills.
    #[must_use]
    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// Emits GPU [`LensSpec`]s for the active/hovered pills.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        self.items
            .iter()
            .filter(|i| i.hover.value > 0.02)
            .map(|i| LensSpec {
                x: i.rect.x,
                y: i.rect.y,
                width: i.rect.width,
                height: i.rect.height,
                corner_radius: 0.5 * i.rect.height,
                opacity: i.hover.value.clamp(0.0, 1.0),
                refraction_boost: 1.0 + 0.35 * i.hover.value,
                rim_boost: 1.0 + 0.45 * i.hover.value,
                tint_rgba: [0.0, 0.0, 0.0, 0.0],
            })
            .collect()
    }

    fn hit_index(&self, x: f32, y: f32) -> Option<usize> {
        self.items
            .iter()
            .position(|i| i.rect.hit_test(x, y, 0.5 * i.rect.height))
    }

    fn sync_targets(&mut self) {
        for (idx, item) in self.items.iter_mut().enumerate() {
            item.hover
                .set_target(if self.hovered == Some(idx) { 1.0 } else { 0.0 });
        }
    }

    fn relayout(&mut self) {
        let gap = 6.0;
        let mut lx = self.bounds.x + gap;
        for item in self.items.iter_mut().filter(|i| i.slot == StatusSlot::Left) {
            item.rect.x = lx;
            lx += item.rect.width + gap;
        }
        let center_w: f32 = self
            .items
            .iter()
            .filter(|i| i.slot == StatusSlot::Center)
            .map(|i| i.rect.width)
            .sum::<f32>();
        let center_n = self
            .items
            .iter()
            .filter(|i| i.slot == StatusSlot::Center)
            .count();
        let total_center = center_w + gap * center_n.saturating_sub(1) as f32;
        let mut cx = self.bounds.x + 0.5 * (self.bounds.width - total_center);
        for item in self
            .items
            .iter_mut()
            .filter(|i| i.slot == StatusSlot::Center)
        {
            item.rect.x = cx;
            cx += item.rect.width + gap;
        }
        let mut rx = self.bounds.x + self.bounds.width - gap;
        for item in self
            .items
            .iter_mut()
            .rev()
            .filter(|i| i.slot == StatusSlot::Right)
        {
            rx -= item.rect.width;
            item.rect.x = rx;
            rx -= gap;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_bar_layouts_slots_and_clicks_pills() {
        let mut bar = GlassStatusBar::new(UiRect::new(0.0, 0.0, 600.0, 32.0));
        let left = bar.push_pill(StatusSlot::Left, 80.0);
        let mid = bar.push_pill(StatusSlot::Center, 100.0);
        let right = bar.push_pill(StatusSlot::Right, 90.0);
        assert_eq!((left, mid, right), (0, 1, 2));

        assert_eq!(
            bar.on_pointer(PointerEvent::Down { x: 40.0, y: 16.0 }),
            Some(0)
        );
        assert_eq!(
            bar.on_pointer(PointerEvent::Down { x: 300.0, y: 16.0 }),
            Some(1)
        );
        assert_eq!(
            bar.on_pointer(PointerEvent::Down { x: 560.0, y: 16.0 }),
            Some(2)
        );
        bar.step(0.1);
        assert_eq!(bar.lenses().len(), 1);
    }
}
