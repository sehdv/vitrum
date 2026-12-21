//! Power-aware frame-rate pacing for minimal idle CPU/GPU overhead.

use std::time::Duration;

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use crate::visibility::WindowVisibility;

/// System power source used to scale background and foreground capture cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Ac,
    Battery,
    Unknown,
}

/// Queries the current Windows AC/battery power state via `GetSystemPowerStatus`.
#[must_use]
pub fn query_power_source() -> PowerSource {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid mutable `SYSTEM_POWER_STATUS` struct.
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return PowerSource::Unknown;
    }
    match status.ACLineStatus {
        0 => PowerSource::Battery,
        1 => PowerSource::Ac,
        _ => PowerSource::Unknown,
    }
}

/// Frame-rate and idle-shutdown policy for the Vitrum engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerPolicy {
    pub foreground_ac_fps: u32,
    pub foreground_battery_fps: u32,
    pub background_fps: u32,
    pub animating_battery_fps: u32,
    /// Duration after which an unused monitor capture session is closed.
    pub idle_session_timeout: Duration,
}

impl Default for PowerPolicy {
    fn default() -> Self {
        Self {
            foreground_ac_fps: 60,
            foreground_battery_fps: 30,
            background_fps: 20,
            animating_battery_fps: 45,
            idle_session_timeout: Duration::from_secs(5),
        }
    }
}

impl PowerPolicy {
    /// Computes the target FPS for a window given its visibility, power state, and animation state.
    /// Returns `0` when the window is not visible and should be skipped completely.
    #[must_use]
    pub fn target_fps(
        self,
        visibility: WindowVisibility,
        power: PowerSource,
        animating: bool,
    ) -> u32 {
        match visibility {
            WindowVisibility::Destroyed | WindowVisibility::Hidden | WindowVisibility::Occluded => {
                0
            }
            WindowVisibility::VisibleForeground => match power {
                PowerSource::Battery => {
                    if animating {
                        self.animating_battery_fps.clamp(1, 240)
                    } else {
                        self.foreground_battery_fps.clamp(1, 240)
                    }
                }
                PowerSource::Ac | PowerSource::Unknown => self.foreground_ac_fps.clamp(1, 240),
            },
            WindowVisibility::VisibleBackground => {
                if animating {
                    self.foreground_battery_fps.clamp(1, 240)
                } else {
                    self.background_fps.clamp(1, 240)
                }
            }
        }
    }

    /// Computes the target frame interval (`None` if the window should not render).
    #[must_use]
    pub fn frame_interval(
        self,
        visibility: WindowVisibility,
        power: PowerSource,
        animating: bool,
    ) -> Option<Duration> {
        let fps = self.target_fps(visibility, power, animating);
        if fps == 0 {
            None
        } else {
            Some(Duration::from_micros(1_000_000 / u64::from(fps)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_policy_returns_none_for_hidden_and_occluded_windows() {
        let p = PowerPolicy::default();
        assert_eq!(
            p.frame_interval(WindowVisibility::Hidden, PowerSource::Ac, false),
            None
        );
        assert_eq!(
            p.frame_interval(WindowVisibility::Occluded, PowerSource::Ac, true),
            None
        );
        assert_eq!(
            p.frame_interval(WindowVisibility::Destroyed, PowerSource::Battery, false),
            None
        );
    }

    #[test]
    fn power_policy_throttles_on_battery_and_background_and_boosts_animations() {
        let p = PowerPolicy::default();
        assert_eq!(
            p.target_fps(WindowVisibility::VisibleForeground, PowerSource::Ac, false),
            60
        );
        assert_eq!(
            p.target_fps(
                WindowVisibility::VisibleForeground,
                PowerSource::Battery,
                false
            ),
            30
        );
        assert_eq!(
            p.target_fps(
                WindowVisibility::VisibleForeground,
                PowerSource::Battery,
                true
            ),
            45
        );
        assert_eq!(
            p.target_fps(WindowVisibility::VisibleBackground, PowerSource::Ac, false),
            20
        );
    }

    #[test]
    fn query_power_source_returns_valid_variant() {
        let src = query_power_source();
        assert!(matches!(
            src,
            PowerSource::Ac | PowerSource::Battery | PowerSource::Unknown
        ));
    }
}
