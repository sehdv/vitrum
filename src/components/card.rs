//! Layered liquid-glass card / sheet container with squircle corners and elevation shadows.

use crate::components::{InteractionState, PointerEvent, UiRect, finite_or};
use crate::shape::{CornerStyle, DropShadow, GlassShape};
use crate::spring::Spring1D;

/// Elevation tier controlling analytical drop shadow spread and hover lift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardElevation {
    Flat,
    #[default]
    Floating,
    Modal,
}

/// Interactive liquid-glass card emitting a squircle [`GlassShape`] and [`DropShadow`].
#[derive(Debug, Clone)]
pub struct GlassCard {
    bounds: UiRect,
    corner_radius: f32,
    squircle_power: f32,
    elevation: CardElevation,
    state: InteractionState,
    lift: Spring1D,
}

impl GlassCard {
    /// Creates a squircle liquid-glass card at `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect, corner_radius: f32, elevation: CardElevation) -> Self {
        Self {
            bounds,
            corner_radius: finite_or(corner_radius, 20.0).max(0.0),
            squircle_power: 4.5,
            elevation,
            state: InteractionState::Idle,
            lift: Spring1D::new(0.0, 22.0),
        }
    }

    /// Processes pointer input for subtle hover elevation.
    pub fn on_pointer(&mut self, event: PointerEvent) {
        match event {
            PointerEvent::Move { x, y } => {
                if self.bounds.hit_test(x, y, self.corner_radius) {
                    self.state = InteractionState::Hovered;
                    self.lift.set_target(1.0);
                } else {
                    self.state = InteractionState::Idle;
                    self.lift.set_target(0.0);
                }
            }
            PointerEvent::Leave => {
                self.state = InteractionState::Idle;
                self.lift.set_target(0.0);
            }
            PointerEvent::Down { .. } | PointerEvent::Up { .. } => {}
        }
    }

    /// Advances hover-lift spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.lift.step(dt_secs)
    }

    /// Emits the GPU-ready [`GlassShape`] for this card.
    #[must_use]
    pub fn shape(&self) -> GlassShape {
        GlassShape::RoundedRect {
            x: self.bounds.x,
            y: self.bounds.y - self.lift.value * 2.0,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius_px: self.corner_radius,
            corner_style: CornerStyle::Squircle(self.squircle_power),
        }
    }

    /// Emits the analytical [`DropShadow`] scaled by elevation tier and hover lift.
    #[must_use]
    pub fn shadow(&self) -> DropShadow {
        let (base_op, base_blur, base_y) = match self.elevation {
            CardElevation::Flat => (0.0, 1.0, 0.0),
            CardElevation::Floating => (0.38, 22.0, 8.0),
            CardElevation::Modal => (0.55, 36.0, 14.0),
        };
        let extra = self.lift.value.clamp(0.0, 1.0);
        DropShadow {
            opacity: (base_op + extra * 0.08).min(0.75),
            blur_px: base_blur + extra * 6.0,
            offset_y_px: base_y + extra * 3.0,
        }
    }

    /// Returns the current hover state.
    #[must_use]
    pub fn state(&self) -> InteractionState {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_card_deepens_shadow_and_lifts_on_hover() {
        let mut card = GlassCard::new(
            UiRect::new(20.0, 20.0, 280.0, 180.0),
            24.0,
            CardElevation::Floating,
        );
        let idle_blur = card.shadow().blur_px;
        card.on_pointer(PointerEvent::Move { x: 100.0, y: 100.0 });
        for _ in 0..90 {
            card.step(1.0 / 60.0);
        }
        assert_eq!(card.state(), InteractionState::Hovered);
        assert!(card.shadow().blur_px > idle_blur + 4.0);
    }
}
