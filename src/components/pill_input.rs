//! Focusable liquid-glass pill text field state with spring focus halo and caret blink phase.

use crate::components::finite_or;
use crate::components::{PointerEvent, UiRect};
use crate::keybind::{KeyCode, Modifiers};
use crate::lens::LensSpec;
use crate::spring::Spring1D;
use crate::text_edit::{TextEdit, TextEvent};

/// Focusable liquid-glass text pill managing buffer editing, focus spring, and caret blink.
#[derive(Debug, Clone)]
pub struct GlassPillInput {
    bounds: UiRect,
    edit: TextEdit,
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
            edit: TextEdit::new("", max_len.max(1), false),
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

    /// Types a printable character at the caret when focused and within `max_len`.
    pub fn push_char(&mut self, ch: char) -> bool {
        let typed = self.focused && self.edit.type_char(ch);
        self.show_caret_if(typed)
    }

    /// Deletes the selection, or the unit before the caret, when focused.
    /// Returns `true` if removed.
    pub fn backspace(&mut self) -> bool {
        self.on_key(Modifiers::NONE, KeyCode::Backspace) == TextEvent::Edited
    }

    /// Replaces the selection with pasted or composed text when focused.
    pub fn insert(&mut self, text: &str) -> bool {
        let inserted = self.focused && self.edit.insert(text);
        self.show_caret_if(inserted)
    }

    /// Removes the selection when focused and returns it for the clipboard.
    pub fn cut(&mut self) -> Option<String> {
        let cut = if self.focused { self.edit.cut() } else { None };
        self.show_caret_if(cut.is_some());
        cut
    }

    /// Returns the selection for the clipboard.
    #[must_use]
    pub fn copy(&self) -> Option<String> {
        self.edit.copy()
    }

    /// Movement, deletion, select all, undo and redo when focused, as
    /// [`TextEdit::on_key`]. Characters go to [`Self::push_char`].
    pub fn on_key(&mut self, modifiers: Modifiers, key: KeyCode) -> TextEvent {
        if !self.focused {
            return TextEvent::Unchanged;
        }
        let event = self.edit.on_key(modifiers, key);
        self.show_caret_if(event != TextEvent::Unchanged);
        event
    }

    /// Puts the caret at a clicked or dragged-to byte `offset` when focused.
    pub fn set_caret(&mut self, offset: usize, extend: bool) {
        self.move_caret(|edit| edit.set_caret(offset, extend));
    }

    /// Selects the word at byte `offset` (double-click) when focused.
    pub fn select_word_at(&mut self, offset: usize) {
        self.move_caret(|edit| edit.select_word_at(offset));
    }

    fn move_caret(&mut self, act: impl FnOnce(&mut TextEdit)) {
        if self.focused {
            let before = (self.edit.caret(), self.edit.selection());
            act(&mut self.edit);
            self.show_caret_if(before != (self.edit.caret(), self.edit.selection()));
        }
    }

    /// Restarts the blink so the caret shows at once after a change.
    fn show_caret_if(&mut self, changed: bool) -> bool {
        if changed {
            self.blink_clock = 0.0;
        }
        changed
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
        self.edit.text()
    }

    /// The text with its caret and selection, for drawing.
    #[must_use]
    pub fn edit(&self) -> &TextEdit {
        &self.edit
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
