//! Window glass geometry: rounded rectangles, capsules, squircles, and analytical drop shadows.

/// Corner curvature profile for glass surfaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CornerStyle {
    /// Standard circular arc corner (`L2` norm).
    Circular,
    /// Continuous-curvature superellipse / squircle corner (`L_p` norm, typically `p = 4.0..5.0`).
    Squircle(f32),
}

impl Default for CornerStyle {
    fn default() -> Self {
        Self::Squircle(4.5)
    }
}

/// Soft analytical drop shadow rendered behind a sub-window glass shape in the same GPU pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropShadow {
    /// Shadow opacity (`0.0` = disabled, `1.0` = maximum).
    pub opacity: f32,
    /// Shadow blur radius in physical pixels.
    pub blur_px: f32,
    /// Vertical offset in physical pixels (positive = downward).
    pub offset_y_px: f32,
}

impl Default for DropShadow {
    fn default() -> Self {
        Self {
            opacity: 0.0,
            blur_px: 24.0,
            offset_y_px: 8.0,
        }
    }
}

/// Geometry of the glass surface inside its host window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GlassShape {
    /// Covers the entire window client area with `corner_radius_px`.
    FullWindow {
        corner_radius_px: f32,
        corner_style: CornerStyle,
    },
    /// Sub-window rounded rectangle in window-local physical pixels (leaves margin for shadow).
    RoundedRect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        corner_radius_px: f32,
        corner_style: CornerStyle,
    },
    /// Pill / capsule shape whose corner radius automatically equals `min(width, height) / 2`.
    Capsule {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
}

impl Default for GlassShape {
    fn default() -> Self {
        Self::FullWindow {
            corner_radius_px: 12.0,
            corner_style: CornerStyle::default(),
        }
    }
}

/// Sanitized, GPU-ready shape rectangle (`center`, `half_size`, `radius`, `squircle_power`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedShape {
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub corner_radius: f32,
    /// `2.0` for circular corners, `> 2.0` (up to `8.0`) for squircle corners.
    pub squircle_power: f32,
    /// Adaptive refraction bevel width in pixels (bounded to at most 1/3 of the short side).
    pub bevel_width: f32,
}

impl GlassShape {
    /// Resolves this shape into sanitized GPU-ready pixel coordinates for a `win_w x win_h` surface.
    #[must_use]
    pub fn resolve(self, win_w: u32, win_h: u32) -> ResolvedShape {
        let fw = win_w.max(1) as f32;
        let fh = win_h.max(1) as f32;

        let (x, y, w, h, radius, style) = match self {
            Self::FullWindow {
                corner_radius_px,
                corner_style,
            } => (0.0, 0.0, fw, fh, corner_radius_px, corner_style),
            Self::RoundedRect {
                x,
                y,
                width,
                height,
                corner_radius_px,
                corner_style,
            } => (
                finite_or(x, 0.0),
                finite_or(y, 0.0),
                finite_or(width, fw).max(1.0),
                finite_or(height, fh).max(1.0),
                corner_radius_px,
                corner_style,
            ),
            Self::Capsule {
                x,
                y,
                width,
                height,
            } => {
                let w = finite_or(width, fw).max(1.0);
                let h = finite_or(height, fh).max(1.0);
                (
                    finite_or(x, 0.0),
                    finite_or(y, 0.0),
                    w,
                    h,
                    0.5 * w.min(h),
                    CornerStyle::Circular,
                )
            }
        };

        let half_w = 0.5 * w;
        let half_h = 0.5 * h;
        let min_half = half_w.min(half_h);
        let corner_radius = finite_or(radius, 0.0).clamp(0.0, min_half);
        let squircle_power = match style {
            CornerStyle::Circular => 2.0,
            CornerStyle::Squircle(p) => finite_or(p, 4.5).clamp(2.0, 8.0),
        };
        let short_side = w.min(h);
        let bevel_width = (short_side * 0.08)
            .clamp(6.0, (short_side / 3.0).max(6.0))
            .min(14.0);

        ResolvedShape {
            center: [x + half_w, y + half_h],
            half_size: [half_w, half_h],
            corner_radius,
            squircle_power,
            bevel_width,
        }
    }

    /// Evaluates the signed distance from point `(px, py)` (in window pixels) to the shape boundary.
    /// Negative inside, `0` on the boundary, positive outside.
    #[must_use]
    pub fn signed_distance(self, win_w: u32, win_h: u32, px: f32, py: f32) -> f32 {
        let r = self.resolve(win_w, win_h);
        sdf_rounded_box(
            [px - r.center[0], py - r.center[1]],
            r.half_size,
            r.corner_radius,
            r.squircle_power,
        )
    }
}

/// Evaluates the signed distance for a centered rounded/squircle box matching the HLSL shader.
#[must_use]
pub fn sdf_rounded_box(p: [f32; 2], half_size: [f32; 2], radius: f32, power: f32) -> f32 {
    let qx = p[0].abs() - (half_size[0] - radius);
    let qy = p[1].abs() - (half_size[1] - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    let outside = if (power - 2.0).abs() < 0.05 {
        ox.hypot(oy)
    } else {
        (ox.powf(power) + oy.powf(power)).powf(1.0 / power)
    };
    let inside = qx.max(qy).min(0.0);
    outside + inside - radius
}

impl DropShadow {
    /// Returns sanitized `(opacity, blur_px, offset_y_px)` safe for GPU upload.
    #[must_use]
    pub fn sanitized(self) -> [f32; 3] {
        [
            finite_or(self.opacity, 0.0).clamp(0.0, 1.0),
            finite_or(self.blur_px, 24.0).clamp(1.0, 128.0),
            finite_or(self.offset_y_px, 8.0).clamp(-64.0, 64.0),
        ]
    }
}

#[inline]
fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_resolves_radius_to_half_short_side() {
        let shape = GlassShape::Capsule {
            x: 20.0,
            y: 10.0,
            width: 200.0,
            height: 44.0,
        };
        let r = shape.resolve(300, 100);
        assert_eq!(r.center, [120.0, 32.0]);
        assert_eq!(r.half_size, [100.0, 22.0]);
        assert_eq!(r.corner_radius, 22.0);
        assert_eq!(r.squircle_power, 2.0);
    }

    #[test]
    fn sdf_is_negative_inside_zero_on_edge_and_positive_outside() {
        let shape = GlassShape::RoundedRect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 60.0,
            corner_radius_px: 10.0,
            corner_style: CornerStyle::Circular,
        };
        assert!(shape.signed_distance(100, 60, 50.0, 30.0) < -20.0);
        assert!(shape.signed_distance(100, 60, 50.0, 0.0).abs() < 1e-4);
        assert!(shape.signed_distance(100, 60, 110.0, 30.0) > 9.0);
    }

    #[test]
    fn non_finite_shape_and_shadow_values_are_sanitized() {
        let shape = GlassShape::RoundedRect {
            x: f32::NAN,
            y: f32::INFINITY,
            width: f32::NAN,
            height: -5.0,
            corner_radius_px: 9999.0,
            corner_style: CornerStyle::Squircle(f32::NAN),
        };
        let r = shape.resolve(400, 200);
        assert!(r.center[0].is_finite() && r.center[1].is_finite());
        assert!(r.corner_radius <= r.half_size[0].min(r.half_size[1]));
        assert!((2.0..=8.0).contains(&r.squircle_power));

        let s = DropShadow {
            opacity: f32::NAN,
            blur_px: -10.0,
            offset_y_px: f32::INFINITY,
        }
        .sanitized();
        assert_eq!(s, [0.0, 1.0, 8.0]);
    }

    #[test]
    fn bevel_width_stays_confined_to_rim_on_large_windows() {
        let large = GlassShape::default().resolve(1280, 720);
        assert!(large.bevel_width >= 6.0 && large.bevel_width <= 14.0);

        let small = GlassShape::Capsule {
            x: 0.0,
            y: 0.0,
            width: 36.0,
            height: 18.0,
        }
        .resolve(400, 300);
        assert!(small.bevel_width >= 6.0 && small.bevel_width <= 14.0);
    }
}
