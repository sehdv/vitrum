//! Spatial circular liquid-glass radial/pie menu with angular sector hit-testing.

use std::f32::consts::TAU;

use crate::components::{PointerEvent, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Circular spatial radial menu that pops open around a cursor origin with sector selection.
#[derive(Debug, Clone)]
pub struct GlassRadialMenu {
    center: [f32; 2],
    inner_radius: f32,
    outer_radius: f32,
    sectors: usize,
    open: bool,
    hovered_sector: Option<usize>,
    open_spring: Spring1D,
}

impl GlassRadialMenu {
    /// Creates a closed radial menu with `sectors` (`>= 2`) angular slices.
    #[must_use]
    pub fn new(inner_radius: f32, outer_radius: f32, sectors: usize) -> Self {
        let inner = finite_or(inner_radius, 28.0).clamp(8.0, 200.0);
        let outer = finite_or(outer_radius, 96.0).max(inner + 24.0);
        Self {
            center: [0.0, 0.0],
            inner_radius: inner,
            outer_radius: outer,
            sectors: sectors.clamp(2, 12),
            open: false,
            hovered_sector: None,
            open_spring: Spring1D::new(0.0, 28.0),
        }
    }

    /// Opens the radial menu centered at `(x, y)`.
    pub fn open_at(&mut self, x: f32, y: f32) {
        self.center = [finite_or(x, 0.0), finite_or(y, 0.0)];
        self.open = true;
        self.hovered_sector = None;
        self.open_spring.set_target(1.0);
    }

    /// Closes the radial menu.
    pub fn close(&mut self) {
        self.open = false;
        self.hovered_sector = None;
        self.open_spring.set_target(0.0);
    }

    /// Processes pointer input. Returns `Some(sector_index)` when a sector is released/clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        if !self.open {
            return None;
        }
        match event {
            PointerEvent::Move { x, y } => {
                self.hovered_sector = self.sector_at(x, y);
                None
            }
            PointerEvent::Up { x, y } | PointerEvent::Down { x, y } => {
                let hit = self.sector_at(x, y);
                self.hovered_sector = hit;
                if matches!(event, PointerEvent::Up { .. }) {
                    self.close();
                    return hit;
                }
                None
            }
            PointerEvent::Leave => {
                self.hovered_sector = None;
                None
            }
        }
    }

    /// Processes a key while open. Arrows move the highlight around the ring, Enter or
    /// Space returns and closes on the highlighted sector, Escape closes.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        if !self.open {
            return None;
        }
        let (n, at) = (self.sectors, self.hovered_sector);
        match key {
            KeyCode::Right | KeyCode::Down => {
                self.hovered_sector = Some(at.map_or(0, |i| (i + 1) % n));
            }
            KeyCode::Left | KeyCode::Up => {
                self.hovered_sector = Some(at.map_or(n - 1, |i| (i + n - 1) % n));
            }
            KeyCode::Enter | KeyCode::Space if at.is_some() => {
                self.close();
                return at;
            }
            KeyCode::Escape => self.close(),
            _ => {}
        }
        None
    }

    /// Advances the open/close spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.open_spring.step(dt_secs)
    }

    /// Returns `true` while the menu is open and takes input.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the number of sectors.
    #[must_use]
    pub fn count(&self) -> usize {
        self.sectors
    }

    /// Returns the currently hovered sector index, if any.
    #[must_use]
    pub fn hovered_sector(&self) -> Option<usize> {
        self.hovered_sector
    }

    /// Emits a GPU [`LensSpec`] for the circular ring (and active sector pill when hovered).
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let p = self.open_spring.value.clamp(0.0, 1.0);
        if p <= 0.02 {
            return Vec::new();
        }
        let r = self.outer_radius * (0.4 + 0.6 * p);
        let mut out = vec![LensSpec {
            x: self.center[0] - r,
            y: self.center[1] - r,
            width: 2.0 * r,
            height: 2.0 * r,
            corner_radius: r,
            opacity: p,
            refraction_boost: 1.35,
            rim_boost: 1.5,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }];
        if let Some(sec) = self.hovered_sector {
            let mid_r = 0.5 * (self.inner_radius + self.outer_radius) * (0.4 + 0.6 * p);
            let angle = ((sec as f32) + 0.5) * (TAU / self.sectors as f32);
            let sx = self.center[0] + mid_r * angle.cos();
            let sy = self.center[1] + mid_r * angle.sin();
            let pill_r = 0.35 * (self.outer_radius - self.inner_radius);
            out.push(LensSpec {
                x: sx - pill_r,
                y: sy - pill_r,
                width: 2.0 * pill_r,
                height: 2.0 * pill_r,
                corner_radius: pill_r,
                opacity: p,
                refraction_boost: 1.65,
                rim_boost: 1.75,
                tint_rgba: [0.0, 0.0, 0.0, 0.0],
            });
        }
        out
    }

    fn sector_at(&self, x: f32, y: f32) -> Option<usize> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let dx = x - self.center[0];
        let dy = y - self.center[1];
        let dist = dx.hypot(dy);
        if dist < self.inner_radius || dist > self.outer_radius {
            return None;
        }
        let mut angle = dy.atan2(dx);
        if angle < 0.0 {
            angle += TAU;
        }
        let idx = ((angle / TAU) * self.sectors as f32).floor() as usize;
        Some(idx.min(self.sectors - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_menu_hits_sectors_and_emits_highlight_lens() {
        let mut menu = GlassRadialMenu::new(24.0, 96.0, 4);
        menu.open_at(200.0, 200.0);
        menu.step(0.15);

        // +X/+Y quadrant -> sector 0 (0..90 deg)
        menu.on_pointer(PointerEvent::Move { x: 250.0, y: 210.0 });
        assert_eq!(menu.hovered_sector(), Some(0));
        assert_eq!(menu.lenses().len(), 2);

        // Inside deadzone -> None
        menu.on_pointer(PointerEvent::Move { x: 205.0, y: 205.0 });
        assert_eq!(menu.hovered_sector(), None);

        // Release in -X/+Y quadrant -> sector 1 (90..180 deg)
        assert_eq!(
            menu.on_pointer(PointerEvent::Up { x: 160.0, y: 240.0 }),
            Some(1)
        );
    }
}
