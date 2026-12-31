//! Liquid glass interactive button with spring hover lift, press compression, and rim boost.

use crate::components::{InteractionState, PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::press::PressDeform;
use crate::spring::Spring1D;

/// Interactive liquid-glass button emitting a dynamic refractive [`LensSpec`].
#[derive(Debug, Clone)]
pub struct GlassButton {
    bounds: UiRect,
    corner_radius: f32,
    state: InteractionState,
    scale: Spring1D,
    rim_boost: Spring1D,
    press: PressDeform,
    /// Seconds left of the press pulse from a key click.
    key_hold: f32,
}

impl GlassButton {
    /// Creates a glass button at `bounds` with `corner_radius` (`>= 0`).
    #[must_use]
    pub fn new(bounds: UiRect, corner_radius: f32) -> Self {
        Self {
            bounds,
            corner_radius: finite_or(corner_radius, 0.0).max(0.0),
            state: InteractionState::Idle,
            scale: Spring1D::new(1.0, 28.0),
            rim_boost: Spring1D::new(1.0, 24.0),
            press: PressDeform::new(),
            key_hold: 0.0,
        }
    }

    /// Creates a pill-shaped glass button.
    #[must_use]
    pub fn pill(bounds: UiRect) -> Self {
        Self::new(bounds, 0.5 * bounds.width.min(bounds.height))
    }

    /// Processes a [`PointerEvent`]. Returns `true` when the button is clicked (released inside).
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        let mut clicked = false;
        match event {
            PointerEvent::Move { x, y } => {
                let inside = self.bounds.hit_test(x, y, self.corner_radius);
                self.state = match (self.state, inside) {
                    (InteractionState::Pressed, _) => InteractionState::Pressed,
                    (_, true) => InteractionState::Hovered,
                    (_, false) => InteractionState::Idle,
                };
                if self.state == InteractionState::Pressed {
                    self.press_at(x, y);
                }
            }
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, self.corner_radius) {
                    self.state = InteractionState::Pressed;
                    self.press_at(x, y);
                }
            }
            PointerEvent::Up { x, y } => {
                let inside = self.bounds.hit_test(x, y, self.corner_radius);
                if self.state == InteractionState::Pressed && inside {
                    clicked = true;
                }
                self.state = if inside {
                    InteractionState::Hovered
                } else {
                    InteractionState::Idle
                };
                self.press.release();
            }
            PointerEvent::Leave => {
                self.state = InteractionState::Idle;
                self.press.release();
            }
        }
        self.sync_targets();
        clicked
    }

    /// `Enter` and `Space` click, with a short press pulse. Returns `true` when clicked.
    pub fn on_key(&mut self, key: KeyCode) -> bool {
        let clicked = matches!(key, KeyCode::Enter | KeyCode::Space);
        if clicked {
            // Kept apart from `state`, so a later pointer `Up` cannot click.
            self.key_hold = 0.12;
            self.sync_targets();
        }
        clicked
    }

    /// Advances spring animations by `dt_secs`. Returns `true` while still animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let held = self.key_hold > 0.0;
        if held && dt_secs.is_finite() && dt_secs > 0.0 {
            self.key_hold -= dt_secs;
            self.sync_targets();
        }
        let a = self.scale.step(dt_secs);
        let b = self.rim_boost.step(dt_secs);
        let c = self.press.step(dt_secs);
        // The step that ends the pulse reports too: it changes the lens.
        a || b || c || held
    }

    /// Returns the [`InteractionState`] as drawn: `Pressed` while a key pulse lasts.
    #[must_use]
    pub fn state(&self) -> InteractionState {
        if self.key_hold > 0.0 {
            InteractionState::Pressed
        } else {
            self.state
        }
    }

    /// Produces a GPU-ready [`LensSpec`] reflecting the current hover/press spring state.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let r = self.bounds.scaled_centered(self.scale.value);
        self.press.apply(LensSpec {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
            corner_radius: (self.corner_radius * self.scale.value).min(0.5 * r.width.min(r.height)),
            opacity: 1.0,
            refraction_boost: match self.state() {
                InteractionState::Idle => 1.15,
                InteractionState::Hovered => 1.35,
                InteractionState::Pressed => 1.50,
            },
            rim_boost: self.rim_boost.value,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    /// Leans towards `(x, y)`, taken relative to the unscaled bounds.
    fn press_at(&mut self, x: f32, y: f32) {
        let [cx, cy] = self.bounds.center();
        // Only reached after a hit inside, so the bounds are not empty.
        self.press.press([
            (x - cx) / (0.5 * self.bounds.width),
            (y - cy) / (0.5 * self.bounds.height),
        ]);
    }

    fn sync_targets(&mut self) {
        match self.state() {
            InteractionState::Idle => {
                self.scale.set_target(1.0);
                self.rim_boost.set_target(1.0);
            }
            InteractionState::Hovered => {
                self.scale.set_target(1.04);
                self.rim_boost.set_target(1.45);
            }
            InteractionState::Pressed => {
                self.scale.set_target(0.95);
                self.rim_boost.set_target(1.75);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_button_lifts_on_hover_compresses_on_press_and_fires_click() {
        let mut btn = GlassButton::pill(UiRect::new(10.0, 10.0, 120.0, 40.0));
        assert!(!btn.on_pointer(PointerEvent::Move { x: 60.0, y: 30.0 }));
        assert_eq!(btn.state(), InteractionState::Hovered);
        for _ in 0..60 {
            btn.step(1.0 / 60.0);
        }
        assert!(btn.lens_spec().width > 123.0);

        assert!(!btn.on_pointer(PointerEvent::Down { x: 60.0, y: 30.0 }));
        assert_eq!(btn.state(), InteractionState::Pressed);
        for _ in 0..60 {
            btn.step(1.0 / 60.0);
        }
        assert!(btn.lens_spec().width < 116.0);

        assert!(btn.on_pointer(PointerEvent::Up { x: 60.0, y: 30.0 }));
        assert_eq!(btn.state(), InteractionState::Hovered);
    }

    #[test]
    fn glass_button_cancels_click_when_released_outside() {
        let mut btn = GlassButton::pill(UiRect::new(0.0, 0.0, 100.0, 40.0));
        assert!(!btn.on_pointer(PointerEvent::Down { x: 50.0, y: 20.0 }));
        assert!(!btn.on_pointer(PointerEvent::Up { x: 200.0, y: 20.0 }));
        assert_eq!(btn.state(), InteractionState::Idle);
    }
}
