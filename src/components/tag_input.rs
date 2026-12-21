//! Liquid glass tag input with removable chip pills.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Interactive glass tag input.
#[derive(Debug, Clone)]
pub struct GlassTagInput {
    bounds: UiRect,
    tags: Vec<String>,
}

impl GlassTagInput {
    /// Creates a tag input with initial `tags`.
    #[must_use]
    pub fn new(bounds: UiRect, tags: Vec<String>) -> Self {
        Self { bounds, tags }
    }

    /// Adds a non-empty unique tag.
    pub fn add_tag(&mut self, tag: &str) {
        let clean = tag.trim();
        if !clean.is_empty() && !self.tags.iter().any(|t| t == clean) {
            self.tags.push(clean.to_string());
        }
    }

    /// Removes the tag at `index`.
    pub fn remove_tag(&mut self, index: usize) {
        if index < self.tags.len() {
            self.tags.remove(index);
        }
    }

    /// Returns the current tags.
    #[must_use]
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// Produces a [`LensSpec`] for the tag input container.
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
    fn tag_input_adds_and_removes() {
        let mut ti = GlassTagInput::new(UiRect::new(0.0, 0.0, 220.0, 32.0), vec!["glass".into()]);
        ti.add_tag("rust");
        ti.add_tag("rust");
        assert_eq!(ti.tags().len(), 2);
        ti.remove_tag(0);
        assert_eq!(ti.tags(), &["rust"]);
    }
}
