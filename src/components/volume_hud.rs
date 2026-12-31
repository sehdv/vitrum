//! Vertical macOS/iOS-style liquid-glass volume/brightness HUD pill with auto-fade.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive vertical liquid-glass HUD pill that expands slightly while adjusting and auto-fades.
#[derive(Debug, Clone)]
pub struct GlassVolumeHud {
    bounds: UiRect,
    level: f32,
    dragging: bool,
    opacity: Spring1D,
    expand: Spring1D,
    fade_timer: f32,
}

impl GlassVolumeHud {
    /// Creates a hidden vertical HUD pill at `bounds` with initial `level` (`0.0..=1.0`).
    #[must_use]
    pub fn new(bounds: UiRect, level: f32) -> Self {
        Self {
            bounds,
            level: finite_or(level, 0.5).clamp(0.0, 1.0),
            dragging: false,
            opacity: Spring1D::new(0.0, 26.0),
            expand: Spring1D::new(1.0, 26.0),
            fade_timer: 0.0,
        }
    }

    /// Sets the level (`0.0..=1.0`), reveals the HUD, and resets the auto-fade timer.
    pub fn set_level(&mut self, level: f32, hold_secs: f32) {
        if level.is_finite() {
            self.level = level.clamp(0.0, 1.0);
        }
        self.opacity.set_target(1.0);
        self.fade_timer = finite_or(hold_secs, 1.6).max(0.1);
    }

    /// Processes vertical pointer drags on the HUD pill. Returns `Some(new_level)` on change.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<f32> {
        let r = 0.5 * self.bounds.width;
        match event {
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, r) {
                    self.dragging = true;
                    self.expand.set_target(1.14);
                    self.opacity.set_target(1.0);
                    return self.update_from_y(y);
                }
                None
            }
            PointerEvent::Move { y, .. } if self.dragging => self.update_from_y(y),
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                if self.dragging {
                    self.dragging = false;
                    self.expand.set_target(1.0);
                    self.fade_timer = 1.4;
                }
                None
            }
            PointerEvent::Move { .. } => None,
        }
    }

    /// Steps the level: arrows by 0.02, Page keys by 0.1, Home and End to the ends.
    /// Every level key reveals the HUD, also at an end. Returns `Some(new_level)` on change.
    pub fn on_key(&mut self, key: KeyCode) -> Option<f32> {
        let next = match key {
            KeyCode::Right | KeyCode::Up => self.level + 0.02,
            KeyCode::Left | KeyCode::Down => self.level - 0.02,
            KeyCode::PageUp => self.level + 0.1,
            KeyCode::PageDown => self.level - 0.1,
            KeyCode::Home => 0.0,
            KeyCode::End => 1.0,
            _ => return None,
        };
        // Summed steps miss the ends by rounding; snap within the pointer's tolerance.
        let next = if next < 1e-4 {
            0.0
        } else if next > 1.0 - 1e-4 {
            1.0
        } else {
            next
        };
        let changed = next != self.level;
        // The same hold as after releasing the pointer.
        self.set_level(next, 1.4);
        changed.then_some(self.level)
    }

    /// Advances springs and auto-fade timer by `dt_secs`. Returns `true` while active.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if !self.dragging && self.fade_timer > 0.0 && dt_secs.is_finite() && dt_secs > 0.0 {
            self.fade_timer -= dt_secs;
            if self.fade_timer <= 0.0 {
                self.opacity.set_target(0.0);
            }
        }
        let a = self.opacity.step(dt_secs);
        let b = self.expand.step(dt_secs);
        a || b || self.fade_timer > 0.0
    }

    /// Returns the current normalized level (`0.0..=1.0`).
    #[must_use]
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Returns the pill [`LensSpec`] while visible.
    #[must_use]
    pub fn pill_lens(&self) -> Option<LensSpec> {
        let op = self.opacity.value.clamp(0.0, 1.0);
        if op <= 0.005 {
            return None;
        }
        let r = self.bounds.scaled_centered(self.expand.value);
        Some(LensSpec {
            x: r.x,
            y: r.y,
            width: r.width.max(1.0),
            height: r.height.max(1.0),
            corner_radius: 0.5 * r.width.min(r.height),
            opacity: op,
            refraction_boost: 1.45,
            rim_boost: 1.55,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn update_from_y(&mut self, y: f32) -> Option<f32> {
        if !y.is_finite() || self.bounds.height <= 0.0 {
            return None;
        }
        // Bottom = 0.0, Top = 1.0
        let next = (1.0 - (y - self.bounds.y) / self.bounds.height).clamp(0.0, 1.0);
        if (next - self.level).abs() > 1e-4 {
            self.level = next;
            Some(next)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_hud_drags_vertically_and_auto_fades() {
        let mut hud = GlassVolumeHud::new(UiRect::new(20.0, 100.0, 44.0, 180.0), 0.2);
        hud.set_level(0.5, 0.3);
        for _ in 0..10 {
            hud.step(1.0 / 60.0);
        }
        assert!(hud.pill_lens().is_some());

        // Drag near top (y=100) -> level ~ 1.0
        let lv = hud
            .on_pointer(PointerEvent::Down { x: 42.0, y: 100.0 })
            .expect("level updated");
        assert!((lv - 1.0).abs() < 0.01);
        hud.on_pointer(PointerEvent::Up { x: 42.0, y: 100.0 });

        for _ in 0..150 {
            hud.step(1.0 / 60.0);
        }
        assert!(hud.pill_lens().is_none());
    }
}
