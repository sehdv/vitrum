//! Liquid glass chat message bubble.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass chat bubble.
#[derive(Debug, Clone)]
pub struct GlassChatBubble {
    bounds: UiRect,
    outgoing: bool,
    text: String,
}

impl GlassChatBubble {
    /// Creates a chat bubble.
    #[must_use]
    pub fn new(bounds: UiRect, outgoing: bool, text: &str) -> Self {
        Self {
            bounds,
            outgoing,
            text: text.to_string(),
        }
    }

    /// Toggles incoming/outgoing alignment.
    pub fn toggle_side(&mut self) {
        self.outgoing = !self.outgoing;
    }

    /// Returns `(outgoing, text)`.
    #[must_use]
    pub fn info(&self) -> (bool, &str) {
        (self.outgoing, &self.text)
    }

    /// Produces a [`LensSpec`] for the bubble.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec::capsule(
            self.bounds.x,
            self.bounds.y,
            self.bounds.width,
            self.bounds.height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_bubble_toggles_side() {
        let mut cb = GlassChatBubble::new(UiRect::new(0.0, 0.0, 200.0, 36.0), true, "Hello");
        cb.toggle_side();
        assert_eq!(cb.info(), (false, "Hello"));
    }
}
