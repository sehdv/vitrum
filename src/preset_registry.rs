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
    /// Creates a registry pre-populated with all 23 built-in [`GlassPreset`] themes.
    #[must_use]
    pub fn with_builtins() -> Self {
        let presets = [
            ("liquid", GlassPreset::Liquid),
            ("frosted", GlassPreset::Frosted),
            ("crystal", GlassPreset::Crystal),
            ("obsidian", GlassPreset::Obsidian),
            ("acrylic", GlassPreset::Acrylic),
            ("light_frost", GlassPreset::LightFrost),
            ("vision_glass", GlassPreset::VisionGlass),
            ("midnight_smoke", GlassPreset::MidnightSmoke),
            ("aurora", GlassPreset::Aurora),
            ("warm_amber", GlassPreset::WarmAmber),
            ("fluted", GlassPreset::Fluted),
            ("reeded", GlassPreset::Reeded),
            ("cross_reeded", GlassPreset::CrossReeded),
            ("prismatic", GlassPreset::Prismatic),
            ("diamond", GlassPreset::Diamond),
            ("hammered", GlassPreset::Hammered),
            ("pebbled", GlassPreset::Pebbled),
            ("seeded", GlassPreset::Seeded),
            ("rain", GlassPreset::Rain),
            ("antique", GlassPreset::Antique),
            ("opal", GlassPreset::Opal),
            ("sea_glass", GlassPreset::SeaGlass),
            ("cobalt", GlassPreset::Cobalt),
        ]
        .map(|(name, preset)| (name.to_owned(), LookParams::from_preset(preset)));
        Self {
            presets: BTreeMap::from(presets),
        }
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
        assert_eq!(reg.names().len(), 23);
        assert_eq!(
            reg.get("LIQUID"),
            Some(LookParams::from_preset(GlassPreset::Liquid))
        );

        reg.register_from_config("midnight", "preset = \"obsidian\"\nfrost = 0.90\n");
        let midnight = reg.get("midnight").expect("custom preset");
        assert!((midnight.frost - 0.90).abs() < 1e-4);
    }

    #[test]
    fn curated_m12_presets_are_registered_and_distinguishable() {
        let reg = PresetRegistry::with_builtins();
        for name in ["vision_glass", "midnight_smoke", "aurora", "warm_amber"] {
            assert!(reg.get(name).is_some(), "missing preset {name}");
        }
        assert_ne!(reg.get("vision_glass"), reg.get("midnight_smoke"));
    }
}
