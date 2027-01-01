//! Morphing liquid-glass search pill / command palette capsule with spring expand/collapse.

use crate::components::{PointerEvent, UiRect};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::SpringRect;

/// Expandable glass capsule that morphs smoothly between compact search pill and wide palette.
#[derive(Debug, Clone)]
pub struct GlassSearchPill {
    collapsed: UiRect,
    expanded: UiRect,
    is_expanded: bool,
    rect: SpringRect,
}

impl GlassSearchPill {
    /// Creates a search pill that springs between `collapsed` and `expanded` rects.
    #[must_use]
    pub fn new(collapsed: UiRect, expanded: UiRect) -> Self {
        let r = 0.5 * collapsed.width.min(collapsed.height);
        Self {
            collapsed,
            expanded,
            is_expanded: false,
            rect: SpringRect::new(
                collapsed.x,
                collapsed.y,
                collapsed.width,
                collapsed.height,
                r,
                22.0,
            ),
        }
    }

    /// Expands or collapses the search pill with a critically-damped spring morph.
    pub fn set_expanded(&mut self, expanded: bool) {
        if self.is_expanded == expanded {
            return;
        }
        self.is_expanded = expanded;
        let t = if expanded {
            self.expanded
        } else {
            self.collapsed
        };
        let r = if expanded {
            20.0_f32.min(0.5 * t.width.min(t.height))
        } else {
            0.5 * t.width.min(t.height)
        };
        self.rect.set_target(t.x, t.y, t.width, t.height, r);
    }

    /// Clicks inside expand the pill; clicks outside while expanded collapse it.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        if let PointerEvent::Down { x, y } = event {
            let cur = UiRect::new(
                self.rect.x.value,
                self.rect.y.value,
                self.rect.width.value,
                self.rect.height.value,
            );
            let inside = cur.hit_test(x, y, self.rect.radius.value);
            if inside && !self.is_expanded {
                self.set_expanded(true);
                return true;
            } else if !inside && self.is_expanded {
                self.set_expanded(false);
                return true;
            }
        }
        false
    }

    /// Enter or Space expands the collapsed pill and Escape collapses the expanded one.
    /// Every other key is left to the text field. Returns `true` if the pill changed.
    pub fn on_key(&mut self, key: KeyCode) -> bool {
        let expand = match key {
            KeyCode::Enter | KeyCode::Space => true,
            KeyCode::Escape => false,
            _ => return false,
        };
        let changed = self.is_expanded != expand;
        self.set_expanded(expand);
        changed
    }

    /// Advances the morph spring by `dt_secs`. Returns `true` while morphing.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.rect.step(dt_secs)
    }

    /// Returns whether the pill is currently expanded.
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.is_expanded
    }

    /// Returns the GPU-ready [`LensSpec`] for the morphing search capsule.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.rect.x.value,
            y: self.rect.y.value,
            width: self.rect.width.value.max(1.0),
            height: self.rect.height.value.max(1.0),
            corner_radius: self.rect.radius.value,
            opacity: 1.0,
            refraction_boost: if self.is_expanded { 1.25 } else { 1.4 },
            rim_boost: 1.4,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_pill_expands_on_inside_click_and_collapses_on_outside_click() {
        let mut pill = GlassSearchPill::new(
            UiRect::new(150.0, 20.0, 140.0, 38.0),
            UiRect::new(40.0, 20.0, 360.0, 220.0),
        );
        assert!(pill.on_pointer(PointerEvent::Down { x: 200.0, y: 38.0 }));
        assert!(pill.is_expanded());
        for _ in 0..90 {
            pill.step(1.0 / 60.0);
        }
        assert!((pill.lens_spec().width - 360.0).abs() < 0.5);

        assert!(pill.on_pointer(PointerEvent::Down { x: 5.0, y: 5.0 }));
        assert!(!pill.is_expanded());
    }
}
