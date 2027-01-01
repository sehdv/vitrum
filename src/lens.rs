//! Dynamic refractive glass lenses (floating pills, tab indicators, buttons, slider thumbs)
//! rendered on top of the main glass surface in the same single GPU pass.

use crate::spring::{Spring1D, SpringRect};

/// Maximum simultaneous refractive lenses composited in a single shader pass.
pub const MAX_LENSES: usize = 16;

/// Target specification for a single floating glass lens in window-local physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensSpec {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub corner_radius: f32,
    /// Opacity (`0.0` = hidden, `1.0` = fully visible).
    pub opacity: f32,
    /// Refraction boost multiplier for this lens (`0.0..=2.0`, default `1.25`).
    pub refraction_boost: f32,
    /// Rim highlight boost (`0.0..=2.0`, default `1.2`).
    pub rim_boost: f32,
    /// Optional volumetric Beer-Lambert tint `(r, g, b, alpha)` (`alpha == 0.0` = pure crystal clear).
    pub tint_rgba: [f32; 4],
}

impl LensSpec {
    /// Creates a capsule-shaped lens at `(x, y, width, height)` with crisp liquid refraction.
    #[must_use]
    pub fn capsule(x: f32, y: f32, width: f32, height: f32) -> Self {
        let w = if width.is_finite() {
            width.max(1.0)
        } else {
            1.0
        };
        let h = if height.is_finite() {
            height.max(1.0)
        } else {
            1.0
        };
        Self {
            x: if x.is_finite() { x } else { 0.0 },
            y: if y.is_finite() { y } else { 0.0 },
            width: w,
            height: h,
            corner_radius: 0.5 * w.min(h),
            opacity: 1.0,
            refraction_boost: 1.25,
            rim_boost: 1.2,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    /// Sets the volumetric Beer-Lambert tint `(r, g, b, alpha)` for this lens.
    #[must_use]
    pub fn with_tint(mut self, r: f32, g: f32, b: f32, alpha: f32) -> Self {
        self.tint_rgba = clamp_tint([r, g, b, alpha]);
        self
    }
}

/// 48-byte HLSL-aligned GPU representation of an active lens.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GpuLens {
    /// `(center_x, center_y, half_w, half_h)` in physical pixels.
    pub rect: [f32; 4],
    /// `(corner_radius, opacity, refraction_boost, rim_boost)`.
    pub params: [f32; 4],
    /// `(tint_r, tint_g, tint_b, tint_alpha)`.
    pub tint: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<GpuLens>() == 48);

struct LensSlot {
    rect: SpringRect,
    opacity: Spring1D,
    refraction_boost: f32,
    rim_boost: f32,
    tint_rgba: [f32; 4],
    active: bool,
}

/// Manages up to [`MAX_LENSES`] spring-animated glass lenses for a window.
pub struct LensBank {
    slots: [Option<LensSlot>; MAX_LENSES],
}

impl Default for LensBank {
    fn default() -> Self {
        Self::new()
    }
}

impl LensBank {
    /// Creates an empty lens bank with all slots inactive.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [const { None }; MAX_LENSES],
        }
    }

    /// Sets or retargets lens `slot` (`0..MAX_LENSES`).
    ///
    /// Passing `Some(spec)` smoothly springs an existing lens to the new rect/opacity (or snaps
    /// position and fades in from `0` if the slot was inactive). Passing `None` smoothly fades
    /// the lens out and deactivates it once settled.
    pub fn set(&mut self, slot: usize, spec: Option<LensSpec>) {
        if slot >= MAX_LENSES {
            return;
        }
        match (spec, &mut self.slots[slot]) {
            (Some(s), Some(existing)) if existing.active => {
                existing
                    .rect
                    .set_target(s.x, s.y, s.width, s.height, s.corner_radius);
                existing.opacity.set_target(clamp01(s.opacity));
                existing.refraction_boost = clamp_boost(s.refraction_boost);
                existing.rim_boost = clamp_boost(s.rim_boost);
                existing.tint_rgba = clamp_tint(s.tint_rgba);
            }
            (Some(s), slot_ref) => {
                let mut opacity = Spring1D::new(0.0, 26.0);
                opacity.set_target(clamp01(s.opacity));
                *slot_ref = Some(LensSlot {
                    rect: SpringRect::new(s.x, s.y, s.width, s.height, s.corner_radius, 24.0),
                    opacity,
                    refraction_boost: clamp_boost(s.refraction_boost),
                    rim_boost: clamp_boost(s.rim_boost),
                    tint_rgba: clamp_tint(s.tint_rgba),
                    active: true,
                });
            }
            (None, Some(existing)) => {
                existing.opacity.set_target(0.0);
            }
            (None, None) => {}
        }
    }

    /// Snaps lens `slot` (`0..MAX_LENSES`) immediately to `spec` without spring lag.
    pub fn set_snapped(&mut self, slot: usize, spec: Option<LensSpec>) {
        if slot >= MAX_LENSES {
            return;
        }
        match spec {
            Some(s) => {
                self.slots[slot] = Some(LensSlot {
                    rect: SpringRect::new(s.x, s.y, s.width, s.height, s.corner_radius, 24.0),
                    opacity: Spring1D::new(clamp01(s.opacity), 26.0),
                    refraction_boost: clamp_boost(s.refraction_boost),
                    rim_boost: clamp_boost(s.rim_boost),
                    tint_rgba: clamp_tint(s.tint_rgba),
                    active: true,
                });
            }
            None => {
                self.slots[slot] = None;
            }
        }
    }

    /// Advances all lens springs by `dt_secs`. Returns `true` if any lens is still animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let mut animating = false;
        for slot in &mut self.slots {
            if let Some(lens) = slot {
                let r_moving = lens.rect.step(dt_secs);
                let o_moving = lens.opacity.step(dt_secs);
                if !o_moving && lens.opacity.value <= 0.002 && lens.opacity.target <= 0.002 {
                    lens.active = false;
                    *slot = None;
                } else if r_moving || o_moving {
                    animating = true;
                }
            }
        }
        animating
    }

    /// Jumps every movement to its end and drops the lenses that were fading out.
    /// Returns `true` if anything shown changed.
    pub(crate) fn finish(&mut self) -> bool {
        // Not the tint: it cannot change here, and a NaN in it never equals itself.
        let shown = |bank: &Self| {
            let lenses = bank.pack_gpu().0.map(|l| (l.rect, l.params));
            let slots = bank.packed().fold(0u16, |m, (slot, _)| m | 1 << slot);
            (lenses, slots)
        };
        let before = shown(self);
        for slot in &mut self.slots {
            if let Some(lens) = slot {
                if lens.opacity.target <= 0.002 {
                    *slot = None;
                    continue;
                }
                let r = &mut lens.rect;
                for s in [
                    &mut r.x,
                    &mut r.y,
                    &mut r.width,
                    &mut r.height,
                    &mut r.radius,
                    &mut lens.opacity,
                ] {
                    s.snap(s.target);
                }
            }
        }
        shown(self) != before
    }

    /// Returns `true` if any lens slot is currently animating.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.slots
            .iter()
            .flatten()
            .any(|l| !l.rect.is_settled() || !l.opacity.is_settled())
    }

    /// Visible lenses with their slot numbers, in the order `pack_gpu` writes them.
    fn packed(&self) -> impl Iterator<Item = (usize, &LensSlot)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, lens)| Some((slot, lens.as_ref()?)))
            .filter(|(_, lens)| {
                let op = lens.opacity.value.clamp(0.0, 1.0);
                let w = lens.rect.width.value.max(0.0);
                let h = lens.rect.height.value.max(0.0);
                !(op <= 0.002 || w < 1.0 || h < 1.0)
            })
    }

    /// Turns a mask of slots into a mask of positions in the `pack_gpu` array.
    #[must_use]
    pub fn packed_mask(&self, slots: u16) -> u32 {
        self.packed()
            .enumerate()
            .filter(|(_, (slot, _))| slots & (1 << slot) != 0)
            .fold(0, |mask, (i, _)| mask | 1 << i)
    }

    /// Packs all visible lenses into a fixed-size GPU array and returns `(array, active_count)`.
    #[must_use]
    pub fn pack_gpu(&self) -> ([GpuLens; MAX_LENSES], u32) {
        let mut out = [GpuLens::default(); MAX_LENSES];
        let mut count = 0usize;
        for (_, lens) in self.packed() {
            let op = lens.opacity.value.clamp(0.0, 1.0);
            let half_w = 0.5 * lens.rect.width.value;
            let half_h = 0.5 * lens.rect.height.value;
            let radius = lens.rect.radius.value.clamp(0.0, half_w.min(half_h));
            out[count] = GpuLens {
                rect: [
                    lens.rect.x.value + half_w,
                    lens.rect.y.value + half_h,
                    half_w,
                    half_h,
                ],
                params: [radius, op, lens.refraction_boost, lens.rim_boost],
                tint: lens.tint_rgba,
            };
            count += 1;
        }
        (out, count as u32)
    }
}

#[inline]
fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// A tint with a part that is not finite is no tint at all.
#[inline]
fn clamp_tint(t: [f32; 4]) -> [f32; 4] {
    if t.iter().all(|v| v.is_finite()) {
        t.map(|v| v.clamp(0.0, 1.0))
    } else {
        [0.0; 4]
    }
}

#[inline]
fn clamp_boost(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 2.0)
    } else {
        1.0
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_lens_finish.rs"]
mod selfcheck_lens_finish;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lens_bank_fades_in_slides_and_fades_out_cleanly() {
        let mut bank = LensBank::new();
        bank.set(0, Some(LensSpec::capsule(10.0, 20.0, 80.0, 32.0)));
        assert!(bank.is_animating());

        for _ in 0..90 {
            bank.step(1.0 / 60.0);
        }
        assert!(!bank.is_animating());
        let (gpu, count) = bank.pack_gpu();
        assert_eq!(count, 1);
        assert!((gpu[0].rect[0] - 50.0).abs() < 0.1);
        assert!((gpu[0].params[1] - 1.0).abs() < 0.01);

        // Slide to new x position
        bank.set(0, Some(LensSpec::capsule(110.0, 20.0, 80.0, 32.0)));
        assert!(bank.is_animating());
        for _ in 0..90 {
            bank.step(1.0 / 60.0);
        }
        let (gpu, _) = bank.pack_gpu();
        assert!((gpu[0].rect[0] - 150.0).abs() < 0.1);

        // Fade out and remove slot
        bank.set(0, None);
        for _ in 0..90 {
            bank.step(1.0 / 60.0);
        }
        let (_, count) = bank.pack_gpu();
        assert_eq!(count, 0);
    }

    #[test]
    fn lens_bank_ignores_out_of_bounds_slot_and_sanitizes_nan() {
        let mut bank = LensBank::new();
        bank.set(
            MAX_LENSES + 5,
            Some(LensSpec::capsule(0.0, 0.0, 50.0, 30.0)),
        );
        let (_, count) = bank.pack_gpu();
        assert_eq!(count, 0);

        let mut bad = LensSpec::capsule(f32::NAN, f32::INFINITY, f32::NAN, 30.0);
        bad.opacity = f32::NAN;
        bad.refraction_boost = f32::INFINITY;
        bank.set(0, Some(bad));
        bank.step(0.1);
        let (gpu, _) = bank.pack_gpu();
        assert!(gpu[0].rect.iter().all(|v| v.is_finite()));
        assert!(gpu[0].params.iter().all(|v| v.is_finite()));
    }
}
