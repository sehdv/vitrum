//! Named runtime preset registry pre-populated with built-in Vitrum glass themes.

use std::collections::BTreeMap;

use crate::config::parse_look_config;
use crate::look::{GlassPreset, LookParams};

/// Stores built-in and custom user-defined [`LookParams`] presets by name.
#[derive(Debug, Clone)]
pub struct PresetRegistry {
    presets: BTreeMap<String, LookParams>,
}

impl Default for PresetRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

impl PresetRegistry {
    /// Creates a registry pre-populated with all 6 built-in [`GlassPreset`] themes.
    #[must_use]
    pub fn with_builtins() -> Self {
        let mut presets = BTreeMap::new();
        presets.insert(
            "liquid".into(),
            LookParams::from_preset(GlassPreset::Liquid),
        );
        presets.insert(
            "frosted".into(),
            LookParams::from_preset(GlassPreset::Frosted),
        );
        presets.insert(
            "crystal".into(),
            LookParams::from_preset(GlassPreset::Crystal),
        );
        presets.insert(
            "obsidian".into(),
            LookParams::from_preset(GlassPreset::Obsidian),
        );
        presets.insert(
            "acrylic".into(),
            LookParams::from_preset(GlassPreset::Acrylic),
        );
        presets.insert(
            "light_frost".into(),
            LookParams::from_preset(GlassPreset::LightFrost),
        );
        Self { presets }
    }

    /// Registers or replaces a named preset (case-insensitive key normalization).
    pub fn register(&mut self, name: &str, look: LookParams) {
        let key = name.trim().to_ascii_lowercase();
        if !key.is_empty() {
            self.presets.insert(key, look);
        }
    }

    /// Parses a `key = value` config string and registers it under `name`.
    pub fn register_from_config(&mut self, name: &str, config_text: &str) {
        self.register(name, parse_look_config(config_text));
    }

    /// Looks up a preset by name (case-insensitive).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<LookParams> {
        self.presets.get(&name.trim().to_ascii_lowercase()).copied()
    }

    /// Returns all registered preset names in sorted order.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.presets.keys().map(String::as_str).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_registry_loads_builtins_and_custom_config_presets() {
        let mut reg = PresetRegistry::with_builtins();
        assert_eq!(reg.names().len(), 6);
        assert_eq!(
            reg.get("LIQUID"),
            Some(LookParams::from_preset(GlassPreset::Liquid))
        );

        reg.register_from_config("midnight", "preset = \"obsidian\"\nfrost = 0.90\n");
        let midnight = reg.get("midnight").expect("custom preset");
        assert!((midnight.frost - 0.90).abs() < 1e-4);
    }
}
