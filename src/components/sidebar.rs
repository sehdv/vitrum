//! Collapsible 3-state liquid-glass sidebar rail (`Hidden`, `Compact`, `Expanded`) with
//! spring-animated hover-to-expand width transitions.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Persistent layout mode of a [`GlassSidebar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarMode {
    Hidden,
    #[default]
    Compact,
    Expanded,
}

/// Interactive collapsible glass sidebar supporting hover-to-expand from compact rail.
#[derive(Debug, Clone)]
pub struct GlassSidebar {
    origin_x: f32,
    origin_y: f32,
    height: f32,
    compact_width: f32,
    expanded_width: f32,
    mode: SidebarMode,
    hover_expanded: bool,
    width: Spring1D,
}

impl GlassSidebar {
    /// Creates a sidebar anchored at `(x, y)` with `height`, `compact_width`, and `expanded_width`.
    #[must_use]
    pub fn new(x: f32, y: f32, height: f32, compact_width: f32, expanded_width: f32) -> Self {
        let compact = finite_or(compact_width, 48.0).clamp(24.0, 120.0);
        let expanded = finite_or(expanded_width, 220.0).clamp(compact + 16.0, 480.0);
        Self {
            origin_x: finite_or(x, 0.0),
            origin_y: finite_or(y, 0.0),
            height: finite_or(height, 400.0).max(1.0),
            compact_width: compact,
            expanded_width: expanded,
            mode: SidebarMode::Compact,
            hover_expanded: false,
            width: Spring1D::new(compact, 24.0),
        }
    }

    /// Sets the persistent [`SidebarMode`] (`Hidden`, `Compact`, or `Expanded`).
    pub fn set_mode(&mut self, mode: SidebarMode) {
        self.mode = mode;
        if mode != SidebarMode::Compact {
            self.hover_expanded = false;
        }
        self.sync_target();
    }

    /// Toggles between `Compact` and `Expanded` (or restores `Compact` from `Hidden`).
    pub fn toggle(&mut self) {
        let next = match self.mode {
            SidebarMode::Hidden => SidebarMode::Compact,
            SidebarMode::Compact => SidebarMode::Expanded,
            SidebarMode::Expanded => SidebarMode::Compact,
        };
        self.set_mode(next);
    }

    /// Enter or Space toggles. Right expands one step and Left collapses to `Compact`;
    /// only the application hides the sidebar.
    pub fn on_key(&mut self, key: KeyCode) {
        match (key, self.mode) {
            (KeyCode::Enter | KeyCode::Space, _) => self.toggle(),
            (KeyCode::Right, SidebarMode::Hidden) | (KeyCode::Left, SidebarMode::Expanded) => {
                self.set_mode(SidebarMode::Compact);
            }
            (KeyCode::Right, SidebarMode::Compact) => self.set_mode(SidebarMode::Expanded),
            _ => {}
        }
    }

    /// Processes pointer hover to temporarily expand a `Compact` sidebar while hovered.
    pub fn on_pointer(&mut self, event: PointerEvent) {
        if self.mode != SidebarMode::Compact {
            return;
        }
        match event {
            PointerEvent::Move { x, y } => {
                let active_w = if self.hover_expanded {
                    self.expanded_width
                } else {
                    self.compact_width
                };
                let hit = UiRect::new(self.origin_x, self.origin_y, active_w, self.height)
                    .hit_test(x, y, 0.0);
                if self.hover_expanded != hit {
                    self.hover_expanded = hit;
                    self.sync_target();
                }
            }
            PointerEvent::Leave => {
                if self.hover_expanded {
                    self.hover_expanded = false;
                    self.sync_target();
                }
            }
            PointerEvent::Down { .. } | PointerEvent::Up { .. } => {}
        }
    }

    /// Advances the width spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.width.step(dt_secs)
    }

    /// Returns the persistent [`SidebarMode`].
    #[must_use]
    pub fn mode(&self) -> SidebarMode {
        self.mode
    }

    /// Returns `true` while the pointer holds a `Compact` rail expanded.
    #[must_use]
    pub fn is_hover_expanded(&self) -> bool {
        self.hover_expanded
    }

    /// Returns the current animated width in pixels.
    #[must_use]
    pub fn current_width(&self) -> f32 {
        self.width.value.max(0.0)
    }

    /// Returns `Some(LensSpec)` when the sidebar has non-zero width.
    #[must_use]
    pub fn lens_spec(&self) -> Option<LensSpec> {
        let w = self.current_width();
        if w < 1.0 {
            return None;
        }
        Some(LensSpec {
            x: self.origin_x,
            y: self.origin_y,
            width: w,
            height: self.height,
            corner_radius: 14.0_f32.min(0.5 * w.min(self.height)),
            opacity: (w / self.compact_width).clamp(0.0, 1.0),
            refraction_boost: 1.15,
            rim_boost: 1.25,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn sync_target(&mut self) {
        let target = match self.mode {
            SidebarMode::Hidden => 0.0,
            SidebarMode::Compact if self.hover_expanded => self.expanded_width,
            SidebarMode::Compact => self.compact_width,
            SidebarMode::Expanded => self.expanded_width,
        };
        self.width.set_target(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_sidebar_hover_expands_from_compact_and_collapses_on_leave() {
        let mut sb = GlassSidebar::new(0.0, 32.0, 600.0, 48.0, 220.0);
        sb.on_pointer(PointerEvent::Move { x: 20.0, y: 120.0 });
        for _ in 0..90 {
            sb.step(1.0 / 60.0);
        }
        assert!((sb.current_width() - 220.0).abs() < 0.5);

        sb.on_pointer(PointerEvent::Leave);
        for _ in 0..90 {
            sb.step(1.0 / 60.0);
        }
        assert!((sb.current_width() - 48.0).abs() < 0.5);

        sb.set_mode(SidebarMode::Hidden);
        for _ in 0..90 {
            sb.step(1.0 / 60.0);
        }
        assert!(sb.lens_spec().is_none());
    }
}
