//! Circular liquid-glass avatar ring with presence state and spring hover lift.

use crate::components::{InteractionState, PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Presence indicator state shown on a [`GlassAvatarRing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresenceState {
    #[default]
    Online,
    Away,
    Busy,
    Offline,
}

/// Circular glass avatar / monogram ring with spring hover scaling and presence badge.
#[derive(Debug, Clone)]
pub struct GlassAvatarRing {
    center: [f32; 2],
    radius: f32,
    presence: PresenceState,
    state: InteractionState,
    scale: Spring1D,
}

impl GlassAvatarRing {
    /// Creates a circular avatar ring centered at `(cx, cy)` with `radius` pixels.
    #[must_use]
    pub fn new(cx: f32, cy: f32, radius: f32) -> Self {
        Self {
            center: [finite_or(cx, 0.0), finite_or(cy, 0.0)],
            radius: finite_or(radius, 22.0).clamp(8.0, 256.0),
            presence: PresenceState::Online,
            state: InteractionState::Idle,
            scale: Spring1D::new(1.0, 26.0),
        }
    }

    /// Updates the presence state.
    pub fn set_presence(&mut self, presence: PresenceState) {
        self.presence = presence;
    }

    /// Returns the current presence state.
    #[must_use]
    pub fn presence(&self) -> PresenceState {
        self.presence
    }

    /// Processes pointer input. Returns `true` when clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        let mut clicked = false;
        match event {
            PointerEvent::Move { x, y } => {
                if self.hit_test(x, y) {
                    if self.state == InteractionState::Idle {
                        self.state = InteractionState::Hovered;
                    }
                } else {
                    self.state = InteractionState::Idle;
                }
            }
            PointerEvent::Down { x, y } => {
                if self.hit_test(x, y) {
                    self.state = InteractionState::Pressed;
                }
            }
            PointerEvent::Up { x, y } => {
                if self.state == InteractionState::Pressed && self.hit_test(x, y) {
                    clicked = true;
                }
                self.state = if self.hit_test(x, y) {
                    InteractionState::Hovered
                } else {
                    InteractionState::Idle
                };
            }
            PointerEvent::Leave => {
                self.state = InteractionState::Idle;
            }
        }
        let target = match self.state {
            InteractionState::Idle => 1.0,
            InteractionState::Hovered => 1.08,
            InteractionState::Pressed => 0.94,
        };
        self.scale.set_target(target);
        clicked
    }

    /// Advances the hover/press spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.scale.step(dt_secs)
    }

    /// Returns the bounding rectangle for the presence indicator dot.
    #[must_use]
    pub fn presence_dot_rect(&self) -> UiRect {
        let r = self.radius * self.scale.value;
        let dot_d = (r * 0.45).clamp(6.0, 18.0);
        let offset = r * 0.707;
        UiRect::new(
            self.center[0] + offset - 0.5 * dot_d,
            self.center[1] + offset - 0.5 * dot_d,
            dot_d,
            dot_d,
        )
    }

    /// Emits a circular GPU [`LensSpec`] for the avatar ring.
    #[must_use]
    pub fn lens(&self) -> LensSpec {
        let r = self.radius * self.scale.value.clamp(0.5, 2.0);
        LensSpec {
            x: self.center[0] - r,
            y: self.center[1] - r,
            width: 2.0 * r,
            height: 2.0 * r,
            corner_radius: r,
            opacity: 1.0,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
            refraction_boost: if self.state == InteractionState::Idle {
                1.15
            } else {
                1.45
            },
            rim_boost: match self.presence {
                PresenceState::Online => 1.5,
                PresenceState::Away => 1.3,
                PresenceState::Busy => 1.4,
                PresenceState::Offline => 0.9,
            },
        }
    }

    fn hit_test(&self, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let dx = x - self.center[0];
        let dy = y - self.center[1];
        dx * dx + dy * dy <= self.radius * self.radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_ring_clicks_scales_and_positions_presence_dot() {
        let mut ring = GlassAvatarRing::new(100.0, 100.0, 24.0);
        ring.set_presence(PresenceState::Busy);
        assert_eq!(ring.presence(), PresenceState::Busy);

        assert!(!ring.on_pointer(PointerEvent::Move { x: 105.0, y: 100.0 }));
        ring.step(0.15);
        assert!(ring.lens().width > 48.0);

        assert!(!ring.on_pointer(PointerEvent::Down { x: 100.0, y: 100.0 }));
        assert!(ring.on_pointer(PointerEvent::Up { x: 100.0, y: 100.0 }));
        assert!(ring.presence_dot_rect().x > 100.0);
    }
}
