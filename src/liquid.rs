//! Window-wide liquid glass values: lens merging, corner shapes, frost
//! gradient and presence.

use crate::components::finite_or;

/// A frost gradient in window fractions (`0..1`): no frost at `start`, full at `end`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrostFade {
    /// Point without frost.
    pub start: [f32; 2],
    /// Point with the look's full frost.
    pub end: [f32; 2],
}

/// Liquid glass parameters, one value per window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiquidParams {
    /// Distance below which lenses join, `0..=64` px; `0` is off.
    pub merge_px: f32,
    /// Lens slots that may join: bit `n` is slot `n`.
    pub merge_slots: u16,
    /// Lens corner power, `2..=8`; `2` is circular.
    pub lens_corner_power: f32,
    /// Pane radii in px: top left, top right, bottom right, bottom left.
    /// `None` keeps the shape's own radius.
    pub corner_radii: Option<[f32; 4]>,
    /// Frost gradient; `None` frosts the whole pane.
    pub frost_fade: Option<FrostFade>,
    /// Strength of the whole effect, `0..=1`.
    pub presence: f32,
}

impl Default for LiquidParams {
    fn default() -> Self {
        Self {
            merge_px: 0.0,
            merge_slots: u16::MAX,
            lens_corner_power: 2.0,
            corner_radii: None,
            frost_fade: None,
            presence: 1.0,
        }
    }
}

impl LiquidParams {
    /// Replaces non-finite values and bounds the rest.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let d = Self::default();
        Self {
            merge_px: finite_or(self.merge_px, d.merge_px).clamp(0.0, 64.0),
            merge_slots: self.merge_slots,
            lens_corner_power: finite_or(self.lens_corner_power, d.lens_corner_power)
                .clamp(2.0, 8.0),
            corner_radii: self
                .corner_radii
                .map(|r| r.map(|v| finite_or(v, 0.0).clamp(0.0, 4096.0))),
            frost_fade: self.frost_fade.and_then(sanitize_fade),
            presence: finite_or(self.presence, d.presence).clamp(0.0, 1.0),
        }
    }

    /// Sanitized shader values. `packed_merge_mask` has one bit per packed lens.
    #[must_use]
    pub fn to_gpu(self, packed_merge_mask: u32) -> GpuLiquid {
        let p = self.sanitized();
        let fade = p.frost_fade.map_or([0.0; 4], |FrostFade { start, end }| {
            let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
            let len_sq = dx * dx + dy * dy;
            [start[0], start[1], dx / len_sq, dy / len_sq]
        });
        GpuLiquid {
            params: [
                p.merge_px,
                (packed_merge_mask & 0xFFFF) as f32,
                p.lens_corner_power,
                p.presence,
            ],
            corner_radii: p.corner_radii.unwrap_or([-1.0; 4]),
            fade,
        }
    }
}

/// Bounds the coordinates first, so ends that the clamp joins are dropped too.
fn sanitize_fade(fade: FrostFade) -> Option<FrostFade> {
    let FrostFade { start, end } = fade;
    if !start.iter().chain(&end).all(|v| v.is_finite()) {
        return None;
    }
    let start = start.map(|v| v.clamp(-4.0, 4.0));
    let end = end.map(|v| v.clamp(-4.0, 4.0));
    ((end[0] - start[0]).hypot(end[1] - start[1]) >= 0.001).then_some(FrostFade { start, end })
}

/// [`LiquidParams`] as the shader reads them.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuLiquid {
    /// `[merge px, packed merge mask, lens corner power, presence]`.
    pub params: [f32; 4],
    /// The four radii, or all `-1` for the shape's own radius.
    pub corner_radii: [f32; 4],
    /// `[start x, start y, g x, g y]` with `t = dot(uv - start, g)`; all `0` is no gradient.
    pub fade: [f32; 4],
}

const _: () = assert!(size_of::<GpuLiquid>() == 48);

impl Default for GpuLiquid {
    fn default() -> Self {
        LiquidParams::default().to_gpu(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_length_is_euclidean_and_checked_after_the_clamp() {
        let kept = |start, end| sanitize_fade(FrostFade { start, end }).is_some();
        assert!(kept([0.0, 0.0], [0.0008, 0.0008]));
        assert!(!kept([0.0, 0.0], [0.0007, 0.0007]));
        assert!(!kept([5.0, 0.0], [6.0, 0.0]));
    }
}
