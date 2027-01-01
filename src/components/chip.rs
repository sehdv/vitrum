//! Selectable liquid-glass filter chip group with spring scale feedback.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

#[derive(Debug, Clone)]
struct ChipItem {
    rect: UiRect,
    selected: bool,
    scale: Spring1D,
}

/// Horizontal group of toggleable liquid-glass filter chips.
#[derive(Debug, Clone)]
pub struct GlassChipGroup {
    chips: Vec<ChipItem>,
    multi_select: bool,
    highlighted: usize,
}

impl GlassChipGroup {
    /// Creates a chip row starting at `(x, y)` with chip `height`, `gap`, and per-chip `widths`.
    #[must_use]
    pub fn new(x: f32, y: f32, height: f32, gap: f32, widths: &[f32], multi_select: bool) -> Self {
        let mut cur_x = finite_or(x, 0.0);
        let y = finite_or(y, 0.0);
        let h = finite_or(height, 30.0).max(16.0);
        let gap = finite_or(gap, 8.0).max(0.0);
        let mut chips = Vec::with_capacity(widths.len());
        for &w in widths {
            let cw = finite_or(w, 64.0).max(20.0);
            chips.push(ChipItem {
                rect: UiRect::new(cur_x, y, cw, h),
                selected: false,
                scale: Spring1D::new(1.0, 28.0),
            });
            cur_x += cw + gap;
        }
        Self {
            chips,
            multi_select,
            highlighted: 0,
        }
    }

    /// The number of chips.
    #[must_use]
    pub fn count(&self) -> usize {
        self.chips.len()
    }

    /// Whether chip `index` is selected, or `None` past the end.
    #[must_use]
    pub fn is_selected(&self, index: usize) -> Option<bool> {
        self.chips.get(index).map(|c| c.selected)
    }

    /// Whether more than one chip can be selected at a time.
    #[must_use]
    pub fn multi_select(&self) -> bool {
        self.multi_select
    }

    /// Toggles chip `index`. Returns the new selected state if valid.
    pub fn toggle(&mut self, index: usize) -> Option<bool> {
        if index >= self.chips.len() {
            return None;
        }
        let next = !self.chips[index].selected;
        if !self.multi_select && next {
            for (i, c) in self.chips.iter_mut().enumerate() {
                if i != index {
                    c.selected = false;
                    c.scale.set_target(1.0);
                }
            }
        }
        self.highlighted = index;
        self.chips[index].selected = next;
        self.chips[index]
            .scale
            .set_target(if next { 1.05 } else { 1.0 });
        Some(next)
    }

    /// Handles pointer clicks, returning `Some((index, selected))` when a chip toggles.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<(usize, bool)> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        let idx = self
            .chips
            .iter()
            .position(|c| c.rect.hit_test(x, y, 0.5 * c.rect.height))?;
        let sel = self.toggle(idx)?;
        Some((idx, sel))
    }

    /// The chip Space and Enter toggle: the one last toggled or moved to, else the first.
    #[must_use]
    pub fn highlighted(&self) -> usize {
        self.highlighted
    }

    /// Left, Right, Home and End move the highlight; Space and Enter toggle it and
    /// return `Some((index, selected))` like [`Self::on_pointer`].
    pub fn on_key(&mut self, key: KeyCode) -> Option<(usize, bool)> {
        let last = self.chips.len().checked_sub(1)?;
        let chip = self.highlighted;
        match key {
            KeyCode::Left => self.highlighted = chip.checked_sub(1).unwrap_or(last),
            KeyCode::Right => self.highlighted = if chip < last { chip + 1 } else { 0 },
            KeyCode::Home => self.highlighted = 0,
            KeyCode::End => self.highlighted = last,
            KeyCode::Space | KeyCode::Enter => {
                return self.toggle(chip).map(|selected| (chip, selected));
            }
            _ => {}
        }
        None
    }

    /// Advances all chip springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let mut moving = false;
        for c in &mut self.chips {
            if c.scale.step(dt_secs) {
                moving = true;
            }
        }
        moving
    }

    /// Returns [`LensSpec`]s for all currently selected chips.
    #[must_use]
    pub fn selected_lenses(&self) -> Vec<LensSpec> {
        self.chips
            .iter()
            .filter(|c| c.selected)
            .map(|c| {
                let r = c.rect.scaled_centered(c.scale.value);
                LensSpec {
                    x: r.x,
                    y: r.y,
                    width: r.width.max(1.0),
                    height: r.height.max(1.0),
                    corner_radius: 0.5 * r.height.min(r.width),
                    opacity: 1.0,
                    refraction_boost: 1.35,
                    rim_boost: 1.45,
                    tint_rgba: [0.0, 0.0, 0.0, 0.0],
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_group_supports_single_and_multi_select_lenses() {
        let mut single = GlassChipGroup::new(0.0, 0.0, 30.0, 8.0, &[60.0, 70.0], false);
        assert_eq!(
            single.on_pointer(PointerEvent::Down { x: 20.0, y: 15.0 }),
            Some((0, true))
        );
        assert_eq!(single.selected_lenses().len(), 1);
        assert_eq!(
            single.on_pointer(PointerEvent::Down { x: 90.0, y: 15.0 }),
            Some((1, true))
        );
        assert_eq!(single.selected_lenses().len(), 1);

        let mut multi = GlassChipGroup::new(0.0, 0.0, 30.0, 8.0, &[60.0, 70.0], true);
        multi.toggle(0);
        multi.toggle(1);
        assert_eq!(multi.selected_lenses().len(), 2);
    }
}
