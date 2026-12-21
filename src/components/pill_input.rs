//! Focusable liquid-glass pill text field state with spring focus halo and caret blink phase.

use crate::components::finite_or;
use crate::components::{PointerEvent, UiRect};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Focusable liquid-glass text pill managing buffer editing, focus spring, and caret blink.
#[derive(Debug, Clone)]
pub struct GlassPillInput {
    bounds: UiRect,
    text: String,
    max_len: usize,
    focused: bool,
    focus_spring: Spring1D,
    blink_clock: f32,
}

impl GlassPillInput {
    /// Creates an unfocused pill input at `bounds` with character limit `max_len` (`>= 1`).
    #[must_use]
    pub fn new(bounds: UiRect, max_len: usize) -> Self {
        Self {
            bounds,
            text: String::new(),
            max_len: max_len.max(1),
            focused: false,
            focus_spring: Spring1D::new(0.0, 28.0),
            blink_clock: 0.0,
        }
    }

    /// Processes pointer clicks to acquire or release keyboard focus.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        if let PointerEvent::Down { x, y } = event {
            let hit = self.bounds.hit_test(x, y, 0.5 * self.bounds.height);
            self.set_focused(hit);
        }
        self.focused
    }

    /// Sets focus explicitly and resets caret blink timer on focus gain.
    pub fn set_focused(&mut self, focused: bool) {
        if focused && !self.focused {
            self.blink_clock = 0.0;
        }
        self.focused = focused;
        self.focus_spring
            .set_target(if focused { 1.0 } else { 0.0 });
    }

    /// Appends a printable character when focused and within `max_len`.
    pub fn push_char(&mut self, ch: char) -> bool {
        if !self.focused || ch.is_control() || self.text.chars().count() >= self.max_len {
            return false;
        }
        self.text.push(ch);
        self.blink_clock = 0.0;
        true
    }

    /// Deletes the last character when focused. Returns `true` if removed.
    pub fn backspace(&mut self) -> bool {
        if !self.focused {
            return false;
        }
        let popped = self.text.pop().is_some();
        if popped {
            self.blink_clock = 0.0;
        }
        popped
    }

    /// Advances focus spring and 1 Hz caret blink clock. Returns `true` while animating or focused.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let dt = finite_or(dt_secs, 0.0).clamp(0.0, 0.25);
        if self.focused {
            self.blink_clock = (self.blink_clock + dt) % 1.0;
        }
        self.focus_spring.step(dt) || self.focused
    }

    /// Returns `true` during the visible half of the caret blink cycle while focused.
    #[must_use]
    pub fn caret_visible(&self) -> bool {
        self.focused && self.blink_clock < 0.5
    }

    /// Returns the current text content.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Emits the pill's [`LensSpec`], boosting rim and refraction when focused.
    #[must_use]
    pub fn lens(&self) -> LensSpec {
        let f = self.focus_spring.value.clamp(0.0, 1.0);
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width.max(1.0),
            height: self.bounds.height.max(1.0),
            corner_radius: 0.5 * self.bounds.height,
            opacity: 1.0,
            refraction_boost: 1.1 + 0.45 * f,
            rim_boost: 1.15 + 0.65 * f,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_input_focuses_edits_respects_max_len_and_blinks_caret() {
        let mut input = GlassPillInput::new(UiRect::new(20.0, 20.0, 240.0, 38.0), 4);
        assert!(!input.push_char('a'));

        assert!(input.on_pointer(PointerEvent::Down { x: 80.0, y: 38.0 }));
        assert!(input.caret_visible());
        assert!(input.push_char('v'));
        assert!(input.push_char('i'));
        assert!(input.push_char('t'));
        assert!(input.push_char('r'));
        assert!(!input.push_char('x'));
        assert_eq!(input.text(), "vitr");
        assert!(input.backspace());
        assert_eq!(input.text(), "vit");

        for _ in 0..3 {
            input.step(0.2);
        }
        assert!(!input.caret_visible());
    }
}
