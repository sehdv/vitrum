//! Lightweight keyboard shortcut registry for glass command palettes, modals, and tabs.

use std::collections::HashMap;

/// Bitflags for keyboard modifier keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
        meta: false,
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        alt: false,
        shift: false,
        meta: false,
    };
    pub const CTRL_SHIFT: Self = Self {
        ctrl: true,
        alt: false,
        shift: true,
        meta: false,
    };
}

/// Platform-agnostic key identifier for UI shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Enter,
    Escape,
    Tab,
    Space,
    Up,
    Down,
    Left,
    Right,
    Backspace,
    /// Jumps to the start.
    Home,
    /// Jumps to the end.
    End,
    /// Moves one page back.
    PageUp,
    /// Moves one page forward.
    PageDown,
    /// Forward delete, distinct from `Backspace`.
    Delete,
    /// Asks for a new item, the counterpart of `Delete`.
    Insert,
}

/// Normalized keyboard shortcut (`Modifiers + KeyCode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: KeyCode,
}

impl Shortcut {
    /// Creates a shortcut, normalizing ASCII characters to lowercase.
    #[must_use]
    pub const fn new(modifiers: Modifiers, key: KeyCode) -> Self {
        let key = match key {
            KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
            other => other,
        };
        Self { modifiers, key }
    }
}

/// Maps keyboard [`Shortcut`]s to typed application actions.
#[derive(Debug, Clone)]
pub struct ShortcutRegistry<Action> {
    bindings: HashMap<Shortcut, Action>,
}

impl<Action> Default for ShortcutRegistry<Action> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Action> ShortcutRegistry<Action> {
    /// Creates an empty shortcut registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bindings: HashMap::new(),
        }
    }

    /// Binds `shortcut` to `action`.
    pub fn bind(&mut self, shortcut: Shortcut, action: Action) {
        self.bindings.insert(shortcut, action);
    }

    /// Looks up the bound action for `(modifiers, key)`.
    #[must_use]
    pub fn resolve(&self, modifiers: Modifiers, key: KeyCode) -> Option<&Action> {
        self.bindings.get(&Shortcut::new(modifiers, key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_registry_normalizes_case_and_matches_modifiers() {
        let mut reg = ShortcutRegistry::new();
        reg.bind(
            Shortcut::new(Modifiers::CTRL, KeyCode::Char('K')),
            "palette",
        );
        reg.bind(Shortcut::new(Modifiers::NONE, KeyCode::Escape), "dismiss");

        assert_eq!(
            reg.resolve(Modifiers::CTRL, KeyCode::Char('k')),
            Some(&"palette")
        );
        assert_eq!(reg.resolve(Modifiers::CTRL_SHIFT, KeyCode::Char('k')), None);
        assert_eq!(
            reg.resolve(Modifiers::NONE, KeyCode::Escape),
            Some(&"dismiss")
        );
    }
}
