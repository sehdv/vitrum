//! Liquid glass alert banner with severity level.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Alert severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertSeverity {
    Info,
    Success,
    Warning,
    Error,
}

/// Glass alert banner.
#[derive(Debug, Clone)]
pub struct GlassAlertBanner {
    bounds: UiRect,
    severity: AlertSeverity,
    dismissed: bool,
}

impl GlassAlertBanner {
    /// Creates an alert banner.
    #[must_use]
    pub fn new(bounds: UiRect, severity: AlertSeverity) -> Self {
        Self {
            bounds,
            severity,
            dismissed: false,
        }
    }

    /// Cycles severity for interactive preview.
    pub fn cycle_severity(&mut self) {
        self.severity = match self.severity {
            AlertSeverity::Info => AlertSeverity::Success,
            AlertSeverity::Success => AlertSeverity::Warning,
            AlertSeverity::Warning => AlertSeverity::Error,
            AlertSeverity::Error => AlertSeverity::Info,
        };
    }

    /// Returns `(severity, dismissed)`.
    #[must_use]
    pub fn state(&self) -> (AlertSeverity, bool) {
        (self.severity, self.dismissed)
    }

    /// Produces a [`LensSpec`] for the banner.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 12.0,
            opacity: if self.dismissed { 0.0 } else { 1.0 },
            refraction_boost: 1.25,
            rim_boost: 1.3,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alert_banner_cycles_severity() {
        let mut ab = GlassAlertBanner::new(UiRect::new(0.0, 0.0, 260.0, 44.0), AlertSeverity::Info);
        ab.cycle_severity();
        assert_eq!(ab.state(), (AlertSeverity::Success, false));
    }
}
