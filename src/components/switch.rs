//! Liquid glass toggle switch with an expanding, spring-animated refractive thumb lens.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive liquid-glass switch supporting 2, 3, 4+ options with velocity-driven liquid stretch.
#[derive(Debug, Clone)]
pub struct GlassSwitch {
    bounds: UiRect,
    option_count: usize,
    selected: usize,
    checked: bool,
    pressed: bool,
    progress: Spring1D,
    swell: Spring1D,
}

impl GlassSwitch {
    /// Creates a 2-option glass switch at `bounds` with initial `checked` state.
    #[must_use]
    pub fn new(bounds: UiRect, checked: bool) -> Self {
        let selected = usize::from(checked);
        Self::multi(bounds, 2, selected)
    }

    /// Creates a multi-option (`option_count >= 2`) flowing glass switch.
    #[must_use]
    pub fn multi(bounds: UiRect, option_count: usize, selected: usize) -> Self {
        let option_count = option_count.max(2);
        let selected = selected.min(option_count - 1);
        Self {
            bounds,
            option_count,
            selected,
            checked: selected > 0,
            pressed: false,
            progress: Spring1D::new(selected as f32, 26.0),
            swell: Spring1D::new(1.0, 30.0),
        }
    }

    /// Dynamically updates the number of options (`>= 2`) for variable-space switches.
    pub fn set_option_count(&mut self, count: usize) {
        self.option_count = count.max(2);
        if self.selected >= self.option_count {
            self.selected = self.option_count - 1;
            self.checked = self.selected > 0;
            self.progress.set_target(self.selected as f32);
        }
    }

    /// Selects option `index` (`0..option_count`) and flows the thumb there.
    pub fn select(&mut self, index: usize) {
        if index < self.option_count {
            self.selected = index;
            self.checked = index > 0;
            self.progress.set_target(index as f32);
        }
    }

    /// Returns the currently selected option index.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Returns the number of options.
    #[must_use]
    pub fn option_count(&self) -> usize {
        self.option_count
    }

    /// Toggles or sets the checked state explicitly (for 2-option switches).
    pub fn set_checked(&mut self, checked: bool) {
        self.select(usize::from(checked));
    }

    /// Processes pointer input. Returns `Some(new_checked)` when toggled.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<bool> {
        let radius = 0.5 * self.bounds.height;
        match event {
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, radius) {
                    self.pressed = true;
                    self.swell.set_target(1.22);
                }
                None
            }
            PointerEvent::Up { x, y } => {
                let was_pressed = self.pressed;
                self.pressed = false;
                self.swell.set_target(1.0);
                if was_pressed && self.bounds.hit_test(x, y, radius) {
                    self.set_checked(!self.checked);
                    Some(self.checked)
                } else {
                    None
                }
            }
            PointerEvent::Leave => {
                self.pressed = false;
                self.swell.set_target(1.0);
                None
            }
            PointerEvent::Move { .. } => None,
        }
    }

    /// Processes a key. Returns `Some(is_checked())` when the selection changed.
    pub fn on_key(&mut self, key: KeyCode) -> Option<bool> {
        self.on_key_multi(key).map(|_| self.checked)
    }

    /// Processes a key. Returns the new selected index when it changed.
    ///
    /// Space and Enter move to the next option and wrap; arrows, Home and End stop at the ends.
    pub fn on_key_multi(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.option_count - 1;
        let next = match key {
            KeyCode::Space | KeyCode::Enter => (self.selected + 1) % self.option_count,
            KeyCode::Left | KeyCode::Up => self.selected.saturating_sub(1),
            KeyCode::Right | KeyCode::Down => (self.selected + 1).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return None,
        };
        if next == self.selected {
            return None;
        }
        self.select(next);
        Some(next)
    }

    /// Processes pointer input for multi-option switches (click or drag across spaces).
    pub fn on_pointer_multi(&mut self, event: PointerEvent) -> Option<usize> {
        let radius = 0.5 * self.bounds.height;
        let map_x = |x: f32| -> usize {
            let rel = ((x - self.bounds.x) / self.bounds.width.max(1.0)).clamp(0.0, 0.9999);
            (rel * self.option_count as f32).floor() as usize
        };
        match event {
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, radius) {
                    self.pressed = true;
                    self.swell.set_target(1.22);
                    let idx = map_x(x);
                    self.select(idx);
                }
                None
            }
            PointerEvent::Move { x, .. } => {
                if self.pressed {
                    let rel = ((x - self.bounds.x) / self.bounds.width.max(1.0)).clamp(0.0, 1.0);
                    let pos = rel * (self.option_count - 1) as f32;
                    self.progress.set_target(pos);
                }
                None
            }
            PointerEvent::Up { x, y } => {
                let was_pressed = self.pressed;
                self.pressed = false;
                self.swell.set_target(1.0);
                if was_pressed {
                    let idx = if self.bounds.hit_test(x, y, radius) {
                        map_x(x)
                    } else {
                        (self.progress.target.round() as usize).min(self.option_count - 1)
                    };
                    self.select(idx);
                    Some(self.selected)
                } else {
                    None
                }
            }
            PointerEvent::Leave => {
                self.pressed = false;
                self.swell.set_target(1.0);
                None
            }
        }
    }

    /// Steps the switch by `delta` on scroll wheel input and returns the new selected index.
    pub fn on_scroll(&mut self, delta: f32) -> usize {
        if delta > 0.0 && self.selected + 1 < self.option_count {
            self.select(self.selected + 1);
        } else if delta < 0.0 && self.selected > 0 {
            self.select(self.selected - 1);
        }
        self.selected
    }

    /// Advances spring animations by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.progress.step(dt_secs);
        let b = self.swell.step(dt_secs);
        a || b
    }

    /// Returns whether the switch is currently checked.
    #[must_use]
    pub fn is_checked(&self) -> bool {
        self.checked
    }

    /// Returns the continuous normalized spring progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let span = (self.option_count.saturating_sub(1)).max(1) as f32;
        (self.progress.value / span).clamp(0.0, 1.0)
    }

    /// Returns the continuous spring position in `0.0..=(option_count - 1)`.
    #[must_use]
    pub fn position(&self) -> f32 {
        self.progress
            .value
            .clamp(0.0, (self.option_count - 1) as f32)
    }

    /// Returns the velocity-driven liquid stretch factor (`>= 1.0`).
    #[must_use]
    pub fn stretch(&self) -> f32 {
        1.0 + (self.progress.velocity.abs() * 0.08).min(0.45)
    }

    /// Returns the GPU-ready [`LensSpec`] for the refractive glass thumb.
    #[must_use]
    pub fn thumb_lens(&self) -> LensSpec {
        let pad = (self.bounds.height * 0.12).clamp(2.0, 6.0);
        let thumb_h = (self.bounds.height - 2.0 * pad).max(4.0);
        let base_w = if self.option_count > 2 {
            ((self.bounds.width - 2.0 * pad) / self.option_count as f32).max(thumb_h)
        } else {
            thumb_h
        };
        let thumb_w = (base_w * self.swell.value * self.stretch())
            .min((self.bounds.width - 2.0 * pad).max(thumb_h));
        let travel = (self.bounds.width - 2.0 * pad - thumb_w).max(0.0);
        let x = self.bounds.x + pad + travel * self.progress();
        let y = self.bounds.y + pad;
        LensSpec {
            x,
            y,
            width: thumb_w,
            height: thumb_h,
            corner_radius: 0.5 * thumb_h,
            opacity: 1.0,
            refraction_boost: if self.pressed { 1.55 } else { 1.3 },
            rim_boost: if self.pressed { 1.6 } else { 1.25 },
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_switch_toggles_and_animates_thumb_across_track() {
        let mut sw = GlassSwitch::new(UiRect::new(0.0, 0.0, 60.0, 32.0), false);
        let off_x = sw.thumb_lens().x;

        assert_eq!(sw.on_pointer(PointerEvent::Down { x: 30.0, y: 16.0 }), None);
        assert_eq!(
            sw.on_pointer(PointerEvent::Up { x: 30.0, y: 16.0 }),
            Some(true)
        );
        assert!(sw.is_checked());

        for _ in 0..90 {
            sw.step(1.0 / 60.0);
        }
        assert!(sw.thumb_lens().x > off_x + 20.0);
        assert!((sw.progress() - 1.0).abs() < 0.01);
    }

    #[test]
    fn glass_switch_swells_thumb_while_pressed() {
        let mut sw = GlassSwitch::new(UiRect::new(0.0, 0.0, 64.0, 32.0), false);
        let base_w = sw.thumb_lens().width;
        sw.on_pointer(PointerEvent::Down { x: 20.0, y: 16.0 });
        for _ in 0..60 {
            sw.step(1.0 / 60.0);
        }
        assert!(sw.thumb_lens().width > base_w + 3.0);
    }
}
